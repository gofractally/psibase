//! The activity line of the node's log (gofractally/psibase#2401).
//!
//! What happens every second or once per request (a block produced, a
//! transaction applied, a request answered) is written at `debug` and
//! counted. In its place the log has one line at `info`, at most once an
//! interval, that says what the node did in that interval:
//!
//! ```text
//! Chain activity: 60 blocks, 60 transactions, 0 failed transactions, 12 requests, 0 failed requests, slowest block 1234 µs, in 60 s
//! ```
//!
//! ("slowest block" only when a block was applied). An interval in which
//! nothing was counted has no line. The C++ node writes the same text:
//! `libraries/psibase/native/src/ActivityLog.cpp`.
//!
//! The figures are the health record's counters: each thread counts in a
//! block of its own ([`super::counters`]; the HTTP threads in
//! `psinode_http::threads::ThreadStats`), and the one thread here sums them
//! once an interval. Nothing is added to the path of a block or a request
//! but a load and a store on the thread's own line.
//!
//! The interval is 60 seconds. `PSIBASE_ACTIVITY_LOG_INTERVAL` in the
//! node's environment sets another, in seconds (a decimal fraction is
//! allowed; 0 turns the line off): a test that waits for the line sets a
//! short one.

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// The environment variable that sets the interval.
pub const INTERVAL_VARIABLE: &str = "PSIBASE_ACTIVITY_LOG_INTERVAL";
pub const DEFAULT_INTERVAL: Duration = Duration::from_secs(60);

/// What the line is made of: totals since the process started, and the
/// slowest block of the window that just ended (0, 0: no block in it).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Totals {
    pub blocks: u64,
    pub transactions: u64,
    pub transactions_failed: u64,
    pub requests: u64,
    /// Requests answered with a 5xx.
    pub requests_failed: u64,
    pub slowest_block_us: u32,
    pub slowest_block_number: u32,
}

/// The line for what happened between two reads of the counters that are
/// `elapsed` apart, or nothing when nothing happened. `now` has the
/// slowest block of that time.
pub fn line(before: &Totals, now: &Totals, elapsed: Duration) -> Option<String> {
    let blocks = now.blocks.wrapping_sub(before.blocks);
    let transactions = now.transactions.wrapping_sub(before.transactions);
    let transactions_failed = now
        .transactions_failed
        .wrapping_sub(before.transactions_failed);
    let requests = now.requests.wrapping_sub(before.requests);
    let requests_failed = now.requests_failed.wrapping_sub(before.requests_failed);
    if blocks == 0
        && transactions == 0
        && transactions_failed == 0
        && requests == 0
        && requests_failed == 0
    {
        return None;
    }
    let mut line = format!(
        "Chain activity: {blocks} blocks, {transactions} transactions, {transactions_failed} failed transactions, \
         {requests} requests, {requests_failed} failed requests"
    );
    if now.slowest_block_number != 0 {
        line.push_str(&format!(", slowest block {} µs", now.slowest_block_us));
    }
    // Whole seconds, rounded; never "in 0 s".
    let seconds = ((elapsed.as_millis() + 500) / 1000).max(1);
    line.push_str(&format!(", in {seconds} s"));
    Some(line)
}

/// The interval for a value of [`INTERVAL_VARIABLE`] (`None`: not set).
/// Zero: no line. A value that is not a number is the default.
pub fn interval(value: Option<&str>) -> Duration {
    let Some(value) = value.filter(|v| !v.is_empty()) else {
        return DEFAULT_INTERVAL;
    };
    // (the C++ node reads it with strtod and takes the whole text or
    // nothing; what both take is a plain decimal number)
    let plain = value.bytes().all(|c| c.is_ascii_digit() || c == b'.');
    match value.parse::<f64>() {
        Ok(seconds) if plain && seconds.is_finite() && seconds <= 86400.0 * 365.0 => {
            Duration::from_millis((seconds * 1000.0).round() as u64)
        }
        _ => DEFAULT_INTERVAL,
    }
}

struct Shared {
    stop: Mutex<bool>,
    wake: Condvar,
}

/// The thread that writes the line. One per process:
/// [`super::counters::NodeCounters::activity`] has one caller.
pub struct ActivityLog {
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl ActivityLog {
    /// Starts the thread unless `interval` is zero. `read`: the totals now
    /// (it ends the window of the slowest block). `write`: the line's way
    /// into the log, at `info`.
    pub fn start(
        interval: Duration,
        mut read: Box<dyn FnMut() -> Totals + Send>,
        write: Box<dyn Fn(&str) + Send>,
    ) -> ActivityLog {
        let shared = Arc::new(Shared {
            stop: Mutex::new(false),
            wake: Condvar::new(),
        });
        if interval.is_zero() {
            return ActivityLog {
                shared,
                thread: None,
            };
        }
        let thread = {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("activity".into())
                .spawn(move || {
                    let mut before = read();
                    let mut at = Instant::now();
                    loop {
                        let mut stop = shared.stop.lock().unwrap_or_else(|e| e.into_inner());
                        loop {
                            if *stop {
                                return;
                            }
                            let left = (at + interval).saturating_duration_since(Instant::now());
                            if left.is_zero() {
                                break;
                            }
                            stop = shared
                                .wake
                                .wait_timeout(stop, left)
                                .unwrap_or_else(|e| e.into_inner())
                                .0;
                        }
                        drop(stop);
                        let now = read();
                        let time = Instant::now();
                        if let Some(line) = line(&before, &now, time - at) {
                            write(&line);
                        }
                        before = now;
                        at = time;
                    }
                })
                .ok()
        };
        ActivityLog { shared, thread }
    }

    /// Stops the thread. What was counted since the last line is not
    /// written.
    pub fn stop(&mut self) {
        *self.shared.stop.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.shared.wake.notify_one();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for ActivityLog {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn totals(
        blocks: u64,
        transactions: u64,
        failed: u64,
        requests: u64,
        requests_failed: u64,
        slowest: (u32, u32),
    ) -> Totals {
        Totals {
            blocks,
            transactions,
            transactions_failed: failed,
            requests,
            requests_failed,
            slowest_block_us: slowest.0,
            slowest_block_number: slowest.1,
        }
    }

    /// The same cases, with the same texts, as the C++ node's
    /// (`libraries/psibase/native/tests/HealthTests.cpp`, "activity: ...").
    #[test]
    fn the_line_says_what_happened_between_two_reads() {
        let start = Totals::default();
        // nothing happened: no line
        assert_eq!(line(&start, &start, Duration::from_secs(60)), None);
        let first = totals(3, 6, 3, 15, 1, (700, 7));
        assert_eq!(
            line(&start, &first, Duration::from_secs(60)).as_deref(),
            Some("Chain activity: 3 blocks, 6 transactions, 3 failed transactions, 15 requests, 1 failed requests, slowest block 700 µs, in 60 s")
        );
        // requests only: a line, without a slowest block
        let second = totals(3, 6, 3, 17, 1, (0, 0));
        assert_eq!(
            line(&first, &second, Duration::from_millis(59_600)).as_deref(),
            Some("Chain activity: 0 blocks, 0 transactions, 0 failed transactions, 2 requests, 0 failed requests, in 60 s")
        );
        assert_eq!(line(&second, &second, Duration::from_secs(60)), None);
        let third = totals(4, 7, 3, 17, 1, (50, 9));
        assert_eq!(
            line(&second, &third, Duration::from_millis(200)).as_deref(),
            Some("Chain activity: 1 blocks, 1 transactions, 0 failed transactions, 0 requests, 0 failed requests, slowest block 50 µs, in 1 s")
        );
        // a failure alone is told
        let fourth = Totals {
            transactions_failed: 4,
            ..third
        };
        assert!(line(&third, &fourth, Duration::from_secs(60))
            .unwrap()
            .contains(" 1 failed transactions, "));
    }

    #[test]
    fn the_interval_is_a_minute_unless_the_environment_says_otherwise() {
        assert_eq!(interval(None), Duration::from_secs(60));
        assert_eq!(interval(Some("")), Duration::from_secs(60));
        assert_eq!(interval(Some("2")), Duration::from_secs(2));
        assert_eq!(interval(Some("0.5")), Duration::from_millis(500));
        assert_eq!(interval(Some("0")), Duration::ZERO);
        assert_eq!(interval(Some("soon")), Duration::from_secs(60));
        assert_eq!(interval(Some("5 s")), Duration::from_secs(60));
        assert_eq!(interval(Some("-1")), Duration::from_secs(60));
    }

    #[test]
    fn the_thread_writes_a_line_for_an_interval_with_activity_and_none_for_one_without() {
        let blocks = Arc::new(AtomicU64::new(0));
        let lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let mut log = {
            let (blocks, lines) = (blocks.clone(), lines.clone());
            ActivityLog::start(
                Duration::from_millis(20),
                Box::new(move || {
                    let n = blocks.load(Ordering::Relaxed);
                    totals(n, n, 0, 0, 0, (0, 0))
                }),
                Box::new(move |line| lines.lock().unwrap().push(line.to_string())),
            )
        };
        // idle: intervals pass, nothing is written
        std::thread::sleep(Duration::from_millis(100));
        assert!(lines.lock().unwrap().is_empty());
        blocks.store(5, Ordering::Relaxed);
        let waited = Instant::now();
        while lines.lock().unwrap().is_empty() && waited.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(100));
        log.stop();
        let lines = lines.lock().unwrap();
        assert_eq!(
            lines.len(),
            1,
            "one line for the one interval in which something happened: {lines:?}"
        );
        assert!(lines[0].starts_with("Chain activity: 5 blocks, 5 transactions, 0 failed transactions, 0 requests, 0 failed requests, in "));
    }

    #[test]
    fn stopping_does_not_wait_for_the_interval_and_zero_starts_no_thread() {
        let started = Instant::now();
        let mut log = ActivityLog::start(
            Duration::from_secs(3600),
            Box::new(Totals::default),
            Box::new(|_| {}),
        );
        log.stop();
        let off = ActivityLog::start(
            Duration::ZERO,
            Box::new(|| panic!("not read")),
            Box::new(|_| {}),
        );
        assert!(off.thread.is_none());
        drop(off);
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
