//! The source side of the admin log stream (`/native/admin/log`): for
//! each reader, a bounded queue of the records its filter passes, in its
//! format. The C++ is `LogReader` and `LogQueue`; the protocol and the
//! differences are in `rust/node/psinode/LOGGING.md`, section "The admin
//! log stream".
//!
//! Who does what:
//!
//! * a thread that logs formats the record for each reader that wants it
//!   and pushes the text ([`Queue::push`]): one short lock of that reader's
//!   queue, never a wait. A queue that is full takes nothing more and
//!   counts what it refused;
//! * the thread that owns the reader's socket is woken (the reader's
//!   [`Wake`]) and takes the texts off ([`Queue::drain`]), at the pace the
//!   socket writes. Where records were refused it gets one marker in their
//!   place, a record that says how many.
//!
//! So a reader that is slow, or gone without a close, costs the node the
//! [`CAPACITY_FRAMES`] / [`CAPACITY_BYTES`] it may hold and nothing else.

use super::config::LogReaderConfig;
use super::filter::Filter;
use super::format::Format;
use super::{Level, Record};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// The most records a reader's queue holds
pub const CAPACITY_FRAMES: usize = 1024;
/// The most bytes of records a reader's queue holds
pub const CAPACITY_BYTES: usize = 1 << 20;

/// Called (on the thread that logged) when a reader's queue gets its first
/// record: it must not block and must not log. It tells the socket's
/// thread to call [`Queue::drain`].
pub type Wake = Box<dyn Fn() + Send + Sync>;

enum Entry {
    Frame(Vec<u8>),
    /// So many records were refused here
    Dropped(u64),
}

struct Inner {
    entries: VecDeque<Entry>,
    frames: usize,
    bytes: usize,
    /// Refused since the last entry
    dropped: u64,
    /// Every record ever refused
    dropped_total: u64,
    /// The format the markers are written in: the reader's
    format: Format,
    closed: bool,
}

/// One reader's records, waiting for its socket
pub struct Queue {
    inner: Mutex<Inner>,
    wake: Wake,
    max_frames: usize,
    max_bytes: usize,
}

/// What a reader's socket says to a record
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    /// Taken; the next one, please
    Yes,
    /// Not now (its own buffer is full): the record stays first in line
    Later,
}

impl Queue {
    pub fn new(wake: Wake) -> Arc<Queue> {
        Queue::with_capacity(wake, CAPACITY_FRAMES, CAPACITY_BYTES)
    }

    pub fn with_capacity(wake: Wake, max_frames: usize, max_bytes: usize) -> Arc<Queue> {
        Arc::new(Queue {
            inner: Mutex::new(Inner {
                entries: VecDeque::new(),
                frames: 0,
                bytes: 0,
                dropped: 0,
                dropped_total: 0,
                format: Format::json(),
                closed: false,
            }),
            wake,
            max_frames,
            max_bytes,
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        // A panic elsewhere must not stop the log.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// One formatted record, from a thread that logs. Never waits: a full
    /// queue refuses it and counts.
    pub fn push(&self, frame: Vec<u8>) {
        let was_empty = {
            let mut inner = self.lock();
            if inner.closed {
                return;
            }
            // Nothing is waiting, not even a marker: the socket's thread
            // is not coming unless it is told.
            let was_empty = inner.entries.is_empty() && inner.dropped == 0;
            if inner.frames >= self.max_frames || inner.bytes + frame.len() > self.max_bytes {
                inner.dropped += 1;
                inner.dropped_total += 1;
            } else {
                if inner.dropped > 0 {
                    // There is room again: what was refused was refused
                    // here.
                    let dropped = std::mem::take(&mut inner.dropped);
                    inner.entries.push_back(Entry::Dropped(dropped));
                }
                inner.frames += 1;
                inner.bytes += frame.len();
                inner.entries.push_back(Entry::Frame(frame));
            }
            was_empty
        };
        if was_empty {
            (self.wake)();
        }
    }

    /// Gives the socket what is waiting, oldest first, until there is
    /// nothing or it says [`Sent::Later`]. Returns how many it took. Called
    /// by the thread that owns the socket: when woken, and again whenever
    /// the socket can take more after a `Later`.
    pub fn drain(&self, send: &mut dyn FnMut(&[u8]) -> Sent) -> usize {
        let mut sent = 0;
        loop {
            let (entry, format) = {
                let mut inner = self.lock();
                let entry = match inner.entries.pop_front() {
                    Some(entry) => entry,
                    // The queue is empty and the last records were
                    // refused: the marker is all there is to say.
                    None if inner.dropped > 0 => Entry::Dropped(std::mem::take(&mut inner.dropped)),
                    None => return sent,
                };
                if let Entry::Frame(frame) = &entry {
                    inner.frames -= 1;
                    inner.bytes -= frame.len();
                }
                (entry, inner.format.clone())
            };
            let result = match &entry {
                Entry::Frame(frame) => send(frame),
                Entry::Dropped(count) => send(&format.format(&dropped_marker(*count))),
            };
            if result == Sent::Later {
                let mut inner = self.lock();
                if let Entry::Frame(frame) = &entry {
                    inner.frames += 1;
                    inner.bytes += frame.len();
                }
                inner.entries.push_front(entry);
                return sent;
            }
            sent += 1;
        }
    }

    /// Records waiting (a marker counts as one)
    pub fn len(&self) -> usize {
        let inner = self.lock();
        inner.entries.len() + (inner.dropped > 0) as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Every record this reader was not given because its queue was full
    pub fn dropped_total(&self) -> u64 {
        self.lock().dropped_total
    }

    pub(crate) fn set_format(&self, format: Format) {
        self.lock().format = format;
    }

    /// The reader is gone: what waits is forgotten and nothing more is
    /// taken.
    pub(crate) fn close(&self) {
        let mut inner = self.lock();
        inner.closed = true;
        inner.entries.clear();
        inner.frames = 0;
        inner.bytes = 0;
        inner.dropped = 0;
    }
}

/// The record a reader gets in place of the ones its queue refused, in its
/// own format (so a page that reads JSON records reads this one too):
/// `Severity` warning, `Channel` `log`, `Message` "`N` log records
/// dropped: this reader is slow".
pub fn dropped_marker(count: u64) -> Record {
    let plural = if count == 1 { "" } else { "s" };
    Record::new(
        Level::Warning,
        format!("{count} log record{plural} dropped: this reader is slow"),
    )
    .with("Channel", "log")
}

/// A reader with a configuration: what the logger keeps of it
pub struct Subscriber {
    pub id: u64,
    pub filter: Option<Filter>,
    pub format: Format,
    pub queue: Arc<Queue>,
}

impl Subscriber {
    pub(crate) fn new(id: u64, config: LogReaderConfig, queue: Arc<Queue>) -> Subscriber {
        queue.set_format(config.format.clone());
        Subscriber {
            id,
            filter: config.filter,
            format: config.format,
            queue,
        }
    }

    /// Formats the record for this reader and queues it, if its filter
    /// passes it.
    pub(crate) fn offer(&self, record: &Record) {
        if self.filter.as_ref().is_some_and(|f| !f.passes(record)) {
            return;
        }
        self.queue.push(self.format.format(record));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn queue(frames: usize, bytes: usize) -> (Arc<Queue>, Arc<AtomicUsize>) {
        let wakes = Arc::new(AtomicUsize::new(0));
        let counter = wakes.clone();
        let wake: Wake = Box::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        (Queue::with_capacity(wake, frames, bytes), wakes)
    }

    fn take_all(queue: &Queue) -> Vec<String> {
        let mut got = Vec::new();
        queue.drain(&mut |frame| {
            got.push(String::from_utf8(frame.to_vec()).unwrap());
            Sent::Yes
        });
        got
    }

    fn message(json: &str) -> String {
        let value: serde_json::Value = serde_json::from_str(json).unwrap();
        value["Message"].as_str().unwrap().to_string()
    }

    #[test]
    fn slow_reader_gets_a_marker_for_what_was_dropped() {
        let (queue, wakes) = queue(3, 1000);
        for i in 0..10 {
            queue.push(format!("r{i}").into_bytes());
        }
        // Woken once, for the first; three held, seven refused
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        assert_eq!(queue.len(), 4);
        assert_eq!(queue.dropped_total(), 7);
        let got = take_all(&queue);
        assert_eq!(got[..3], ["r0", "r1", "r2"]);
        assert_eq!(got.len(), 4);
        // The marker is a record in the reader's format (JSON until it
        // says otherwise), where the refused records would have been
        let marker: serde_json::Value = serde_json::from_str(&got[3]).unwrap();
        assert_eq!(
            marker["Message"],
            "7 log records dropped: this reader is slow"
        );
        assert_eq!(marker["Severity"], "warning");
        assert!(marker["TimeStamp"].is_string());
        assert!(queue.is_empty());

        // Room again while records are still waiting: the marker is
        // between what came before and what came after
        for i in 0..5 {
            queue.push(format!("s{i}").into_bytes());
        }
        assert_eq!(wakes.load(Ordering::SeqCst), 2);
        let mut first = Vec::new();
        let mut budget = 2;
        queue.drain(&mut |frame| {
            if budget == 0 {
                return Sent::Later;
            }
            budget -= 1;
            first.push(String::from_utf8(frame.to_vec()).unwrap());
            Sent::Yes
        });
        assert_eq!(first, ["s0", "s1"]);
        queue.push(b"s5".to_vec());
        queue.push(b"s6".to_vec());
        queue.push(b"s7".to_vec());
        let got = take_all(&queue);
        assert_eq!(got.len(), 5);
        assert_eq!(got[0], "s2");
        assert_eq!(
            message(&got[1]),
            "2 log records dropped: this reader is slow"
        );
        assert_eq!(got[2], "s5");
        assert_eq!(got[3], "s6");
        assert_eq!(
            message(&got[4]),
            "1 log record dropped: this reader is slow"
        );
        assert_eq!(queue.dropped_total(), 10);
        // (not woken for records pushed onto a queue that is being read)
        assert_eq!(wakes.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn bounded_by_bytes_and_closed() {
        let (queue, _) = queue(100, 10);
        queue.push(vec![b'a'; 6]);
        queue.push(vec![b'b'; 6]);
        queue.push(vec![b'c'; 4]);
        assert_eq!(queue.dropped_total(), 1);
        assert_eq!(queue.len(), 3);
        // A record longer than the whole queue is refused, not held
        let (big, _) = super::tests::queue(100, 10);
        big.push(vec![b'x'; 11]);
        assert_eq!(big.dropped_total(), 1);
        assert_eq!(take_all(&big).len(), 1);

        queue.close();
        queue.push(b"late".to_vec());
        assert!(queue.is_empty());
        assert!(take_all(&queue).is_empty());
    }

    #[test]
    fn a_logging_thread_never_waits_for_a_reader() {
        // A reader that never reads: 100,000 records from four threads
        // return at once, and the queue holds its capacity.
        let (queue, _) = queue(CAPACITY_FRAMES, CAPACITY_BYTES);
        let started = std::time::Instant::now();
        std::thread::scope(|scope| {
            for t in 0..4 {
                let queue = &queue;
                scope.spawn(move || {
                    for i in 0..25_000 {
                        queue.push(format!("thread {t} record {i}").into_bytes());
                    }
                });
            }
        });
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
        assert_eq!(queue.len(), CAPACITY_FRAMES + 1);
        assert_eq!(queue.dropped_total(), 100_000 - CAPACITY_FRAMES as u64);
    }
}
