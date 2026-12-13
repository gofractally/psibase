//! The logger of a process: the configured loggers and the readers of the
//! admin log stream, fed records.
//!
//! This stands where Boost.Log's core and sinks stand in the C++. The
//! contract (logger types, keys, rotation, the stream) is written out in
//! `rust/node/psinode/LOGGING.md`.
//!
//! | Sink | C++ | Here |
//! |---|---|---|
//! | `console` | `std::clog`, flushed after every record | standard error, the same |
//! | `file` | Boost's `text_file_backend` | [`super::rotation::FileSink`]: the same patterns, rotation and collection |
//! | `local` | a datagram to a unix socket for each record | the same |
//! | `pipe` | `/bin/sh -c command` in the database directory, fed the records | the same, except that a command that exits is not restarted (neither is it in the C++) |
//!
//! A record is written with a newline after it unless its text already
//! ends with one (Boost's default, `auto_newline_mode::insert_if_missing`);
//! the `local` and `pipe` sinks get the text as it is.
//!
//! ## What a record costs
//!
//! * A record nobody wants costs its caller one load of an atomic:
//!   [`Logger::wants`] answers from a table of (channel, severity) that is
//!   rebuilt when the loggers or the readers change. No lock, no
//!   allocation, no formatting. The table is exact for filters on
//!   `Severity` and `Channel`; a filter on anything else (`PeerId = 3`)
//!   lets its channel and severity through and is decided on the record.
//! * A record somebody may want is made, and each logger and reader
//!   filters it, and only one that passes it formats it. The set of
//!   loggers is read without a lock (each thread keeps the current one and
//!   checks a generation number).
//! * Writing takes the lock of the one logger written to (two threads
//!   cannot write a file at once). A reader of the stream costs a push
//!   onto its bounded queue ([`super::stream`]).
//!
//! ## Failures
//!
//! A logger whose write fails (a full disk, a syslog daemon that is not
//! there, a command that has exited) loses the record, counts it, and goes
//! on: nothing is raised to the code that logged. The first record it can
//! write again is preceded by one that says how many were lost and why.
//! (In the C++ a failure to open the next file is an exception thrown out
//! of the logging statement.)

use super::config::{Backend, Config, FileSinkConfig, LogReaderConfig, SinkConfig};
use super::filter::{ChannelIs, Filter};
use super::rotation::{Clock, FileSink, Files, RealFiles, SystemClock};
use super::stream::{Queue, Sent, Subscriber, Wake};
use super::{Level, LogError, Record};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

// ---------------------------------------------------------------------------
// Channels, for the table of what is wanted

/// The channels with a row of their own in the table. A record of any
/// other channel is looked up in the row [`OTHER`], one with none in
/// [`NO_CHANNEL`].
pub const CHANNELS: [&str; 9] = [
    "chain",
    "block",
    "consensus",
    "p2p",
    "p2p-link",
    "http",
    "service",
    "transaction",
    "log",
];
pub const NO_CHANNEL: usize = CHANNELS.len();
pub const OTHER: usize = CHANNELS.len() + 1;
const SLOTS: usize = CHANNELS.len() + 2;

/// The row of a channel
pub fn slot(channel: Option<&str>) -> usize {
    match channel {
        None => NO_CHANNEL,
        Some(name) => CHANNELS.iter().position(|c| *c == name).unwrap_or(OTHER),
    }
}

/// For each row, the severities (one bit each) a filter could pass
fn wanted_by(filter: Option<&Filter>) -> [u8; SLOTS] {
    let mut table = [0u8; SLOTS];
    for (index, bits) in table.iter_mut().enumerate() {
        let channel = match index {
            NO_CHANNEL => ChannelIs::Absent,
            OTHER => ChannelIs::Unknown,
            _ => ChannelIs::Named(CHANNELS[index].as_bytes()),
        };
        for level in Level::ALL {
            if filter.map_or(true, |f| f.could_pass(level, channel)) {
                *bits |= 1 << level as u32;
            }
        }
    }
    table
}

// ---------------------------------------------------------------------------
// Sinks

trait Out: Send {
    fn consume(&mut self, text: &[u8]) -> std::io::Result<()>;
    /// The logger is being taken away.
    fn close(&mut self) {}
    /// A file logger: whether it writes the files of this configuration
    fn same_files(&self, _config: &FileSinkConfig) -> bool {
        false
    }
    /// A file logger: takes the limits and times of a configuration with
    /// the same files
    fn reconfigure(&mut self, _config: &FileSinkConfig) {}
}

/// What a logger that has been removed writes to
struct Closed;

impl Out for Closed {
    fn consume(&mut self, _text: &[u8]) -> std::io::Result<()> {
        Ok(())
    }
}

struct Console;

impl Out for Console {
    fn consume(&mut self, text: &[u8]) -> std::io::Result<()> {
        let stderr = std::io::stderr();
        let mut out = stderr.lock();
        out.write_all(text)?;
        if text.last() != Some(&b'\n') {
            out.write_all(b"\n")?;
        }
        out.flush()
    }
}

impl Out for FileSink {
    fn consume(&mut self, text: &[u8]) -> std::io::Result<()> {
        FileSink::consume(self, text)
    }
    fn close(&mut self) {
        FileSink::close(self)
    }
    fn same_files(&self, config: &FileSinkConfig) -> bool {
        FileSink::same_files(self, config)
    }
    fn reconfigure(&mut self, config: &FileSinkConfig) {
        FileSink::reconfigure(self, config)
    }
}

struct Local(std::os::unix::net::UnixDatagram);

impl Out for Local {
    fn consume(&mut self, text: &[u8]) -> std::io::Result<()> {
        self.0.send(text).map(|_| ())
    }
}

struct Pipe {
    child: Option<std::process::Child>,
}

impl Out for Pipe {
    fn consume(&mut self, text: &[u8]) -> std::io::Result<()> {
        match self.child.as_mut().and_then(|c| c.stdin.as_mut()) {
            Some(stdin) => {
                stdin.write_all(text)?;
                stdin.flush()
            }
            None => Err(std::io::ErrorKind::BrokenPipe.into()),
        }
    }

    fn close(&mut self) {
        // Closing its input ends a well-behaved command; give it a moment
        // and then stop it, as the C++ does when a logger is replaced.
        let Some(mut child) = self.child.take() else {
            return;
        };
        drop(child.stdin.take());
        // (The C++ waits 100 ms. A second: on a loaded machine a command
        // that was about to write what it had read is not cut short.)
        for _ in 0..100 {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        self.close();
    }
}

/// What a logger has written and lost
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SinkStats {
    /// Records written
    pub written: u64,
    /// Records lost to a write that failed, ever
    pub lost: u64,
}

struct Output {
    out: Box<dyn Out>,
    stats: SinkStats,
    /// Lost since the last record that could be written
    lost_now: u64,
    last_error: String,
}

/// One configured logger. Its filter and format are its own (a
/// reconfiguration makes a new `Sink`); what it writes to is shared with
/// the `Sink` before it, so that an open file stays open.
struct Sink {
    config: SinkConfig,
    wanted: [u8; SLOTS],
    output: Arc<Mutex<Output>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic while a record was being written must not silence the log.
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The record a logger writes before the first one it can write again:
/// `Severity` warning, `Channel` `log`.
pub fn lost_marker(count: u64, error: &str) -> Record {
    let plural = if count == 1 { "" } else { "s" };
    Record::new(
        Level::Warning,
        format!("{count} log record{plural} lost: {error}"),
    )
    .with("Channel", "log")
}

impl Sink {
    fn render(&self, record: &Record) -> Vec<u8> {
        match &self.config.format {
            Some(format) => format.format(record),
            // No format: the message as it is
            None => record.str("Message").unwrap_or_default().to_vec(),
        }
    }

    fn offer(&self, record: &Record) {
        if self
            .config
            .filter
            .as_ref()
            .is_some_and(|f| !f.passes(record))
        {
            return;
        }
        let text = self.render(record);
        let mut output = lock(&self.output);
        if output.lost_now > 0 {
            let marker = self.render(&lost_marker(output.lost_now, &output.last_error));
            if output.out.consume(&marker).is_err() {
                output.lost_now += 1;
                output.stats.lost += 1;
                return;
            }
            output.lost_now = 0;
        }
        match output.out.consume(&text) {
            Ok(()) => output.stats.written += 1,
            Err(e) => {
                output.lost_now += 1;
                output.stats.lost += 1;
                output.last_error = e.to_string();
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The logger

/// What a thread that logs reads: the loggers and the readers as they are
/// now. Replaced whole, never changed.
struct Snapshot {
    sinks: Vec<Arc<Sink>>,
    subscribers: Vec<Arc<Subscriber>>,
}

struct Reader {
    queue: Arc<Queue>,
    /// `None` until its first configuration (it is sent nothing until
    /// then)
    subscriber: Option<Arc<Subscriber>>,
}

struct State {
    snapshot: Arc<Snapshot>,
    sinks: BTreeMap<String, Arc<Sink>>,
    readers: BTreeMap<u64, Reader>,
    root: PathBuf,
}

/// The loggers of a process and the readers of its log stream.
pub struct Logger {
    id: u64,
    state: Mutex<State>,
    generation: AtomicU64,
    wanted: [AtomicU8; SLOTS],
    clock: Arc<dyn Clock>,
    files: Arc<dyn Files>,
    /// Told when what is wanted changed (the node sets the `log` crate's
    /// level from it).
    on_change: Mutex<Option<Box<dyn Fn(&Logger) + Send + Sync>>>,
}

thread_local! {
    /// The snapshot this thread last read: (logger, generation, snapshot)
    static CURRENT: RefCell<Option<(u64, u64, Arc<Snapshot>)>> = const { RefCell::new(None) };
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

impl Default for Logger {
    fn default() -> Self {
        Logger::new()
    }
}

impl Logger {
    /// A logger with no loggers: nothing is wanted.
    pub fn new() -> Logger {
        Logger::with(Arc::new(SystemClock), Arc::new(RealFiles))
    }

    /// For tests: another clock, other files
    pub fn with(clock: Arc<dyn Clock>, files: Arc<dyn Files>) -> Logger {
        Logger {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            state: Mutex::new(State {
                snapshot: Arc::new(Snapshot {
                    sinks: Vec::new(),
                    subscribers: Vec::new(),
                }),
                sinks: BTreeMap::new(),
                readers: BTreeMap::new(),
                root: PathBuf::new(),
            }),
            generation: AtomicU64::new(0),
            wanted: [const { AtomicU8::new(0) }; SLOTS],
            clock,
            files,
            on_change: Mutex::new(None),
        }
    }

    /// The process's own
    pub fn global() -> &'static Logger {
        static GLOBAL: std::sync::OnceLock<Logger> = std::sync::OnceLock::new();
        GLOBAL.get_or_init(Logger::new)
    }

    /// `f` is called now and whenever what is wanted changes.
    pub fn on_change(&self, f: impl Fn(&Logger) + Send + Sync + 'static) {
        f(self);
        *lock(&self.on_change) = Some(Box::new(f));
    }

    /// Whether any logger or reader could want a record of this channel
    /// row ([`slot`]) and severity. One atomic load.
    #[inline]
    pub fn wants(&self, slot: usize, severity: Level) -> bool {
        self.wanted[slot].load(Ordering::Relaxed) & (1 << severity as u32) != 0
    }

    /// The least severity anything wants, on any channel; `None`: nothing
    /// is logged at all.
    pub fn least_wanted(&self) -> Option<Level> {
        let all = self
            .wanted
            .iter()
            .fold(0u8, |bits, slot| bits | slot.load(Ordering::Relaxed));
        Level::ALL
            .into_iter()
            .find(|level| all & (1 << *level as u32) != 0)
    }

    fn snapshot(&self) -> Arc<Snapshot> {
        let generation = self.generation.load(Ordering::Acquire);
        CURRENT.with(|current| {
            let mut current = current.borrow_mut();
            match &*current {
                Some((id, at, snapshot)) if *id == self.id && *at == generation => snapshot.clone(),
                _ => {
                    // (The generation is read again under the lock: the
                    // snapshot is the one of that number or a newer one,
                    // and then the next record reads again.)
                    let state = lock(&self.state);
                    let generation = self.generation.load(Ordering::Acquire);
                    let snapshot = state.snapshot.clone();
                    *current = Some((self.id, generation, snapshot.clone()));
                    snapshot
                }
            }
        })
    }

    /// Gives the record to every logger and reader whose filter it passes.
    pub fn log(&self, record: &Record) {
        let snapshot = self.snapshot();
        for sink in &snapshot.sinks {
            sink.offer(record);
        }
        for subscriber in &snapshot.subscribers {
            subscriber.offer(record);
        }
    }

    /// Whether any logger is configured (C++ `set_logging_enabled`)
    pub fn enabled(&self) -> bool {
        !lock(&self.state).sinks.is_empty()
    }

    /// Publishes the state: a new snapshot and a new table.
    fn publish(&self, state: &mut State) {
        let snapshot = Snapshot {
            sinks: state.sinks.values().cloned().collect(),
            subscribers: state
                .readers
                .values()
                .filter_map(|r| r.subscriber.clone())
                .collect(),
        };
        let mut table = [0u8; SLOTS];
        let rows = snapshot.sinks.iter().map(|s| s.wanted).chain(
            snapshot
                .subscribers
                .iter()
                .map(|s| wanted_by(s.filter.as_ref())),
        );
        for row in rows {
            for (bits, wanted) in table.iter_mut().zip(row) {
                *bits |= wanted;
            }
        }
        state.snapshot = Arc::new(snapshot);
        // Wanted first: a thread that sees the new table and the old
        // snapshot loses nothing the old loggers wanted, and a record for
        // a new logger is its first a moment later.
        for (slot, bits) in self.wanted.iter().zip(table) {
            slot.store(bits, Ordering::Relaxed);
        }
        self.generation.fetch_add(1, Ordering::Release);
    }

    fn changed(&self) {
        if let Some(f) = &*lock(&self.on_change) {
            f(self);
        }
    }

    // -- the configured loggers

    /// Replaces the set of loggers with those of `config`, all at once:
    /// every record is given either to the old set or to the new one. On
    /// an error nothing has changed.
    ///
    /// A logger that keeps its name and what it writes to (the same files,
    /// socket or command) keeps it open and takes the new filter, format,
    /// limits and rotation time (C++ `update_sink`). Any other logger is
    /// closed (a file that has records is rotated, a command gets its end
    /// of input) and the new one started. `root` is the database
    /// directory: where a `pipe` command runs.
    pub fn reload(&self, config: &Config, root: &Path) -> Result<(), LogError> {
        let mut state = lock(&self.state);
        // 1. Everything that can be refused, before anything is touched.
        enum Plan {
            /// The same files, socket or command
            Keep,
            /// A file logger is started in step 2: the one it replaces
            /// must have rotated its file first.
            StartFile,
            Start(Box<dyn Out>),
        }
        let mut plans = Vec::new();
        for (name, sink) in &config.sinks {
            let kept = state
                .sinks
                .get(name)
                .is_some_and(|old| same_output(&old.config, sink, &old.output));
            plans.push(match (kept, &sink.backend) {
                (true, _) => Plan::Keep,
                (false, Backend::File(file)) => {
                    FileSink::check(file)?;
                    Plan::StartFile
                }
                (false, _) => Plan::Start(start(sink, root)?),
            });
        }
        // 2. The new set. A logger that keeps its name keeps its output
        // object, whatever it writes to now: a record another thread is
        // giving to the old set at this moment is written by the new
        // logger of that name.
        let mut old = std::mem::take(&mut state.sinks);
        for ((name, sink), plan) in config.sinks.iter().zip(plans) {
            let output = match old.remove(name) {
                Some(old) => old.output.clone(),
                None => Arc::new(Mutex::new(Output {
                    out: Box::new(Closed),
                    stats: SinkStats::default(),
                    lost_now: 0,
                    last_error: String::new(),
                })),
            };
            {
                let mut output = lock(&output);
                let out = match plan {
                    Plan::Keep => {
                        if let Backend::File(file) = &sink.backend {
                            output.out.reconfigure(file);
                        }
                        None
                    }
                    Plan::Start(out) => Some(out),
                    Plan::StartFile => {
                        output.out.close();
                        match &sink.backend {
                            Backend::File(file) => {
                                FileSink::new(file, self.clock.clone(), self.files.clone())
                                    .ok()
                                    .map(|file| Box::new(file) as Box<dyn Out>)
                            }
                            _ => None,
                        }
                    }
                };
                if let Some(out) = out {
                    output.out.close();
                    output.out = out;
                }
            }
            state.sinks.insert(
                name.clone(),
                Arc::new(Sink {
                    config: sink.clone(),
                    wanted: wanted_by(sink.filter.as_ref()),
                    output,
                }),
            );
        }
        // 3. The loggers that are no more.
        for sink in old.into_values() {
            let mut output = lock(&sink.output);
            output.out.close();
            output.out = Box::new(Closed);
        }
        state.root = root.to_path_buf();
        self.publish(&mut state);
        drop(state);
        self.changed();
        Ok(())
    }

    /// The configuration of the running loggers (C++ `Config::get`)
    pub fn config(&self) -> Config {
        let state = lock(&self.state);
        Config {
            sinks: state
                .sinks
                .iter()
                .map(|(name, sink)| (name.clone(), sink.config.clone()))
                .collect(),
        }
    }

    /// What each logger has written and lost, by name
    pub fn stats(&self) -> BTreeMap<String, SinkStats> {
        let state = lock(&self.state);
        state
            .sinks
            .iter()
            .map(|(name, sink)| (name.clone(), lock(&sink.output).stats))
            .collect()
    }

    /// Stops every logger (a file that has records is rotated, a `pipe`
    /// command gets its end of input). The readers of the stream stay.
    pub fn shutdown(&self) {
        let mut state = lock(&self.state);
        for sink in std::mem::take(&mut state.sinks).into_values() {
            let mut output = lock(&sink.output);
            output.out.close();
            output.out = Box::new(Closed);
        }
        self.publish(&mut state);
        drop(state);
        self.changed();
    }

    // -- the readers of the log stream

    /// A reader has connected. It is sent nothing until it has sent a
    /// configuration ([`Logger::stream_configure`]). `wake` is called by a
    /// thread that logs when the reader's empty queue gets a record: it
    /// must not block or log; it tells the socket's thread to call
    /// [`Logger::stream_deliver`].
    pub fn stream_open(&self, id: u64, wake: Wake) {
        let mut state = lock(&self.state);
        if let Some(old) = state.readers.insert(
            id,
            Reader {
                queue: Queue::new(wake),
                subscriber: None,
            },
        ) {
            old.queue.close();
            self.publish(&mut state);
        }
    }

    /// A message from the reader: `{"filter": <text>, "format": <text>}`,
    /// both optional (no filter: every record; no format: `{Json}`). From
    /// the next record on, the reader gets what this says. `Err` is the
    /// text to close its socket with (close code 1008, as the C++).
    pub fn stream_configure(&self, id: u64, json: &str) -> Result<(), LogError> {
        let config = LogReaderConfig::parse(json)?;
        let mut state = lock(&self.state);
        let Some(reader) = state.readers.get_mut(&id) else {
            return Err(LogError("no such log reader".into()));
        };
        reader.subscriber = Some(Arc::new(Subscriber::new(id, config, reader.queue.clone())));
        self.publish(&mut state);
        drop(state);
        self.changed();
        Ok(())
    }

    /// The reader is gone.
    pub fn stream_close(&self, id: u64) {
        let mut state = lock(&self.state);
        if let Some(reader) = state.readers.remove(&id) {
            reader.queue.close();
            self.publish(&mut state);
            drop(state);
            self.changed();
        }
    }

    /// Gives one reader's socket what is waiting for it, oldest first,
    /// one record a call of `send`, until there is nothing or `send` says
    /// [`Sent::Later`]. Returns how many were taken. Called by the thread
    /// that owns the socket: after `wake`, and again when the socket can
    /// take more after a `Later`.
    pub fn stream_deliver(&self, id: u64, send: &mut dyn FnMut(&[u8]) -> Sent) -> usize {
        let queue = lock(&self.state).readers.get(&id).map(|r| r.queue.clone());
        queue.map_or(0, |queue| queue.drain(send))
    }

    /// The same for every reader: `send_to_subscriber(id, record)`.
    pub fn stream_deliver_all(
        &self,
        send_to_subscriber: &mut dyn FnMut(u64, &[u8]) -> Sent,
    ) -> usize {
        let queues: Vec<(u64, Arc<Queue>)> = lock(&self.state)
            .readers
            .iter()
            .map(|(id, r)| (*id, r.queue.clone()))
            .collect();
        queues
            .iter()
            .map(|(id, queue)| queue.drain(&mut |frame| send_to_subscriber(*id, frame)))
            .sum()
    }

    /// For each reader: records waiting, records it was not given
    pub fn stream_stats(&self) -> BTreeMap<u64, (usize, u64)> {
        let state = lock(&self.state);
        state
            .readers
            .iter()
            .map(|(id, r)| (*id, (r.queue.len(), r.queue.dropped_total())))
            .collect()
    }
}

/// Whether a logger of configuration `new` can go on writing to what the
/// logger of configuration `old` writes to.
fn same_output(old: &SinkConfig, new: &SinkConfig, output: &Mutex<Output>) -> bool {
    match (&old.backend, &new.backend) {
        (Backend::Console, Backend::Console) => true,
        (Backend::File(_), Backend::File(new)) => lock(output).out.same_files(new),
        (Backend::Local(a), Backend::Local(b)) => a == b,
        (Backend::Pipe(a), Backend::Pipe(b)) => a == b,
        _ => false,
    }
}

fn start(config: &SinkConfig, root: &Path) -> Result<Box<dyn Out>, LogError> {
    Ok(match &config.backend {
        Backend::Console | Backend::File(_) => Box::new(Console),
        Backend::Local(local) => {
            let socket = std::os::unix::net::UnixDatagram::unbound()
                .and_then(|s| s.connect(&local.path).map(|_| s))
                .map_err(|e| LogError(format!("{}: {e}", local.path.display())))?;
            Box::new(Local(socket))
        }
        Backend::Pipe(pipe) => {
            let child = std::process::Command::new("/bin/sh")
                .arg("-c")
                .arg(&pipe.command)
                .current_dir(root)
                .stdin(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| LogError(format!("{}: {e}", pipe.command)))?;
            Box::new(Pipe { child: Some(child) })
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::rotation::tests::{temp_dir, FakeClock, FullDisk};
    use std::sync::atomic::AtomicBool;

    fn config(dir: &Path, options: &[(&str, &str)]) -> Config {
        Config::from_options(options.iter().copied(), dir).unwrap()
    }

    fn record(severity: Level, channel: Option<&str>, message: &str) -> Record {
        let mut record = Record::new(severity, message);
        if let Some(channel) = channel {
            record.set("Channel", channel);
        }
        record
    }

    fn read(path: PathBuf) -> String {
        std::fs::read_to_string(path).unwrap_or_default()
    }

    #[test]
    fn file_and_pipe() {
        let dir = temp_dir("core");
        let config = config(
            &dir,
            &[
                ("logger.f.filename", "out.log"),
                ("logger.f.filter", "Severity >= warning"),
                ("logger.f.format", "{Severity}: {Message}"),
                ("logger.f.type", "file"),
                ("logger.p.command", "cat > piped.log"),
                ("logger.p.format", "{Message};"),
                ("logger.p.type", "pipe"),
            ],
        );
        let logger = Logger::new();
        assert!(!logger.enabled());
        logger.reload(&config, &dir).unwrap();
        assert!(logger.enabled());
        logger.log(
            &Record::empty()
                .with("Message", "one")
                .with("Severity", Level::Info),
        );
        logger.log(
            &Record::empty()
                .with("Message", "two")
                .with("Severity", Level::Error),
        );
        logger.log(
            &Record::empty()
                .with("Message", "three\n")
                .with("Severity", Level::Critical),
        );
        assert_eq!(
            logger.stats()["f"],
            SinkStats {
                written: 2,
                lost: 0
            }
        );
        assert_eq!(
            logger.stats()["p"],
            SinkStats {
                written: 3,
                lost: 0
            }
        );
        logger.shutdown();
        assert!(!logger.enabled());
        assert_eq!(read(dir.join("out.log")), "error: two\ncritical: three \n");
        assert_eq!(read(dir.join("piped.log")), "one;two;three ;");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_is_wanted() {
        let dir = temp_dir("wanted");
        let logger = Logger::new();
        let all = |logger: &Logger, slot: usize| -> Vec<Level> {
            Level::ALL
                .into_iter()
                .filter(|l| logger.wants(slot, *l))
                .collect()
        };
        // No logger: nothing, on any channel
        for slot in 0..SLOTS {
            assert!(all(&logger, slot).is_empty());
        }
        assert_eq!(logger.least_wanted(), None);

        logger
            .reload(
                &config(
                    &dir,
                    &[
                        ("logger.a.filter", "Severity >= info or Channel = http"),
                        ("logger.a.type", "pipe"),
                        ("logger.a.command", "cat > /dev/null"),
                        ("logger.b.filter", "Severity >= error and not Channel = p2p"),
                        ("logger.b.type", "pipe"),
                        ("logger.b.command", "cat > /dev/null"),
                    ],
                ),
                &dir,
            )
            .unwrap();
        let from_info = &Level::ALL[1..];
        assert_eq!(all(&logger, slot(Some("chain"))), from_info);
        assert_eq!(all(&logger, slot(Some("http"))), Level::ALL);
        assert_eq!(all(&logger, NO_CHANNEL), from_info);
        assert_eq!(all(&logger, slot(Some("some::module"))), Level::ALL);
        assert_eq!(logger.least_wanted(), Some(Level::Debug));

        // A filter on something that is not known beforehand lets its
        // severity through; `Message` is never there for a logger
        logger
            .reload(
                &config(
                    &dir,
                    &[
                        (
                            "logger.a.filter",
                            "PeerId = 3 and Severity >= warning and Channel = p2p",
                        ),
                        ("logger.a.type", "pipe"),
                        ("logger.a.command", "cat > /dev/null"),
                        ("logger.b.filter", "Message and Severity >= debug"),
                        ("logger.b.type", "pipe"),
                        ("logger.b.command", "cat > /dev/null"),
                    ],
                ),
                &dir,
            )
            .unwrap();
        assert_eq!(all(&logger, slot(Some("p2p"))), &Level::ALL[3..]);
        assert!(all(&logger, slot(Some("chain"))).is_empty());
        assert!(all(&logger, NO_CHANNEL).is_empty());
        assert_eq!(all(&logger, OTHER), &Level::ALL[3..]);
        assert_eq!(logger.least_wanted(), Some(Level::Warning));

        // A reader of the stream counts, from its first configuration on
        logger.stream_open(7, Box::new(|| {}));
        assert!(all(&logger, slot(Some("chain"))).is_empty());
        logger
            .stream_configure(7, r#"{"filter":"Channel = chain and Severity < info"}"#)
            .unwrap();
        assert_eq!(all(&logger, slot(Some("chain"))), [Level::Debug]);
        logger.stream_close(7);
        assert!(all(&logger, slot(Some("chain"))).is_empty());

        // The node is told each time
        let told = Arc::new(Mutex::new(Vec::new()));
        let sink = told.clone();
        logger.on_change(move |logger| sink.lock().unwrap().push(logger.least_wanted()));
        logger.shutdown();
        assert_eq!(*told.lock().unwrap(), [Some(Level::Warning), None]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn full_disk_loses_records_and_says_so() {
        let dir = temp_dir("corefull");
        let full = Arc::new(AtomicBool::new(false));
        let logger = Logger::with(
            FakeClock::at("2026-12-06T10:00:00Z"),
            Arc::new(FullDisk(full.clone())),
        );
        logger
            .reload(
                &config(
                    &dir,
                    &[
                        ("logger.f.filename", "node.log"),
                        ("logger.f.format", "[{Severity}] {Message}"),
                        ("logger.f.type", "file"),
                        ("logger.g.filename", "other.log"),
                        ("logger.g.format", "{Message}"),
                        ("logger.g.filter", "Severity >= error"),
                        ("logger.g.type", "file"),
                    ],
                ),
                &dir,
            )
            .unwrap();
        logger.log(&record(Level::Info, None, "before"));
        full.store(true, Ordering::SeqCst);
        // Logging goes on returning; nothing is raised
        for i in 0..3 {
            logger.log(&record(Level::Info, None, &format!("lost {i}")));
        }
        assert_eq!(
            logger.stats()["f"],
            SinkStats {
                written: 1,
                lost: 3
            }
        );
        // (the other logger was not written to: nothing lost there)
        assert_eq!(logger.stats()["g"], SinkStats::default());
        full.store(false, Ordering::SeqCst);
        logger.log(&record(Level::Info, None, "after"));
        logger.log(&record(Level::Error, None, "later"));
        assert_eq!(
            logger.stats()["f"],
            SinkStats {
                written: 3,
                lost: 3
            }
        );
        assert_eq!(
            read(dir.join("node.log")),
            "[info] before\n[warning] 3 log records lost: No space left on device (os error 28)\n[info] after\n[error] later\n"
        );
        assert_eq!(read(dir.join("other.log")), "later\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reload_replaces_the_set() {
        let dir = temp_dir("reload");
        let logger = Logger::with(FakeClock::at("2026-12-06T10:00:00Z"), Arc::new(RealFiles));
        let first = config(
            &dir,
            &[
                ("logger.keep.filename", "keep.log"),
                ("logger.keep.target", "keep-%N.log"),
                ("logger.keep.format", "1 {Message}"),
                ("logger.keep.type", "file"),
                ("logger.gone.filename", "gone.log"),
                ("logger.gone.target", "gone-%N.log"),
                ("logger.gone.format", "{Message}"),
                ("logger.gone.type", "file"),
                ("logger.moved.filename", "moved.log"),
                ("logger.moved.target", "moved-%N.log"),
                ("logger.moved.format", "{Message}"),
                ("logger.moved.type", "file"),
                ("logger.cmd.command", "cat > cmd-a.log"),
                ("logger.cmd.format", "{Message};"),
                ("logger.cmd.type", "pipe"),
            ],
        );
        logger.reload(&first, &dir).unwrap();
        logger.log(&record(Level::Info, None, "a"));

        // Refused: nothing changes, not even the loggers before the bad one
        let bad = Config::from_options(
            [
                ("logger.cmd.command", "cat > cmd-b.log"),
                ("logger.cmd.type", "pipe"),
                ("logger.keep.filename", "elsewhere.log"),
                ("logger.keep.type", "file"),
                ("logger.zz.filename", "bad-%Q.log"),
                ("logger.zz.type", "file"),
            ],
            &dir,
        )
        .unwrap();
        let error = logger.reload(&bad, &dir).unwrap_err();
        assert_eq!(
            error.0,
            "file logger: unsupported placeholder in the file name pattern: bad-%Q.log"
        );
        assert_eq!(
            logger.config().sinks.keys().collect::<Vec<_>>(),
            ["cmd", "gone", "keep", "moved"]
        );
        logger.log(&record(Level::Info, None, "b"));
        assert_eq!(read(dir.join("keep.log")), "1 a\n1 b\n");
        assert!(!dir.join("elsewhere.log").exists());

        let second = config(
            &dir,
            &[
                // The same files: the file stays open, the format is new
                ("logger.keep.filename", "keep.log"),
                ("logger.keep.target", "keep-%N.log"),
                ("logger.keep.format", "2 {Message}"),
                ("logger.keep.filter", "Severity >= info"),
                ("logger.keep.rotationSize", "1000"),
                ("logger.keep.type", "file"),
                // Another file: the old one is rotated
                ("logger.moved.filename", "moved2.log"),
                ("logger.moved.target", "moved-%N.log"),
                ("logger.moved.format", "{Message}"),
                ("logger.moved.type", "file"),
                // Another command: the old one gets its end of input
                ("logger.cmd.command", "cat > cmd-b.log"),
                ("logger.cmd.format", "{Message};"),
                ("logger.cmd.type", "pipe"),
                ("logger.new.filename", "new.log"),
                ("logger.new.format", "{Message}"),
                ("logger.new.type", "file"),
            ],
        );
        logger.reload(&second, &dir).unwrap();
        assert_eq!(
            logger.config().sinks.keys().collect::<Vec<_>>(),
            ["cmd", "keep", "moved", "new"]
        );
        assert_eq!(logger.config().sinks["keep"].format_str, "2 {Message}");
        logger.log(&record(Level::Info, None, "c"));
        logger.log(&record(Level::Debug, None, "d"));
        assert_eq!(read(dir.join("keep.log")), "1 a\n1 b\n2 c\n");
        assert_eq!(read(dir.join("gone-0.log")), "a\nb\n");
        assert!(!dir.join("gone.log").exists());
        assert_eq!(read(dir.join("moved-0.log")), "a\nb\n");
        assert_eq!(read(dir.join("moved2.log")), "c\nd\n");
        assert_eq!(read(dir.join("cmd-a.log")), "a;b;");
        assert_eq!(read(dir.join("new.log")), "c\nd\n");
        // What the kept logger wrote is counted on
        assert_eq!(logger.stats()["keep"].written, 3);
        logger.shutdown();
        assert_eq!(read(dir.join("cmd-b.log")), "c;d;");
        assert_eq!(read(dir.join("keep-0.log")), "1 a\n1 b\n2 c\n");
        assert_eq!(read(dir.join("moved-1.log")), "c\nd\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn records_while_the_set_is_replaced() {
        // Four threads log while the loggers are replaced a hundred times
        // between two files: every record is in one file or the other.
        let dir = temp_dir("race");
        let logger = Logger::new();
        let make = |name: &str| {
            config(
                &dir,
                &[
                    ("logger.f.filename", name),
                    ("logger.f.format", "{Message}"),
                    ("logger.f.type", "file"),
                ],
            )
        };
        let (a, b) = (make("a.log"), make("b.log"));
        logger.reload(&a, &dir).unwrap();
        std::thread::scope(|scope| {
            for t in 0..4 {
                let logger = &logger;
                scope.spawn(move || {
                    for i in 0..500 {
                        logger.log(&record(Level::Info, None, &format!("{t}-{i}")));
                    }
                });
            }
            for i in 0..100 {
                logger
                    .reload(if i % 2 == 0 { &b } else { &a }, &dir)
                    .unwrap();
            }
        });
        logger.shutdown();
        let mut lines: Vec<String> = [read(dir.join("a.log")), read(dir.join("b.log"))]
            .iter()
            .flat_map(|text| text.lines().map(String::from).collect::<Vec<_>>())
            .collect();
        lines.sort();
        let mut expected: Vec<String> = (0..4)
            .flat_map(|t| (0..500).map(move |i| format!("{t}-{i}")))
            .collect();
        expected.sort();
        assert_eq!(lines, expected);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stream_readers() {
        let logger = Logger::new();
        let woken = Arc::new(AtomicU64::new(0));
        let counter = woken.clone();
        logger.stream_open(
            1,
            Box::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
            }),
        );
        let take = |id: u64| {
            let mut got = Vec::new();
            logger.stream_deliver(id, &mut |frame| {
                got.push(String::from_utf8(frame.to_vec()).unwrap());
                Sent::Yes
            });
            got
        };
        // Nothing is sent before the reader's first configuration
        logger.log(&record(Level::Error, Some("chain"), "too early"));
        assert!(take(1).is_empty());
        assert!(!logger.wants(slot(Some("chain")), Level::Error));

        // A configuration that is refused: the text to close with
        let refused = logger
            .stream_configure(1, r#"{"filter":"Severity >= loud"}"#)
            .unwrap_err();
        assert_eq!(refused.0, "not a valid log level: \"loud\"");
        assert!(logger.stream_configure(1, "not json").is_err());
        assert!(logger.stream_configure(2, "{}").is_err());

        // The default: every record, as JSON
        logger.stream_configure(1, "{}").unwrap();
        logger.log(
            &record(Level::Debug, Some("p2p"), "hello").with("PeerId", crate::log::Value::Int(3)),
        );
        assert_eq!(woken.load(Ordering::SeqCst), 1);
        let got = take(1);
        assert_eq!(got.len(), 1);
        let json: serde_json::Value = serde_json::from_str(&got[0]).unwrap();
        assert_eq!(json["Message"], "hello");
        assert_eq!(json["Severity"], "debug");
        assert_eq!(json["Channel"], serde_json::Value::Null);
        assert!(
            json["TimeStamp"].is_string()
                && json["Host"].is_string()
                && json["ProcessId"].is_number()
        );

        // A filter and a format of its own; a second reader with another
        logger
            .stream_configure(1, r#"{"filter":"Severity >= warning or Channel = block","format":"{Severity} {Channel}: {Message}"}"#)
            .unwrap();
        logger.stream_open(2, Box::new(|| {}));
        logger
            .stream_configure(2, r#"{"filter":"Channel = p2p","format":"{Message}"}"#)
            .unwrap();
        logger.log(&record(Level::Info, Some("chain"), "not this"));
        logger.log(&record(Level::Info, Some("block"), "a block"));
        logger.log(&record(Level::Warning, Some("p2p"), "a warning"));
        assert_eq!(take(1), ["info block: a block", "warning p2p: a warning"]);
        assert_eq!(take(2), ["a warning"]);
        assert!(!logger.wants(slot(Some("chain")), Level::Info));
        assert!(logger.wants(slot(Some("chain")), Level::Warning));
        assert!(logger.wants(slot(Some("p2p")), Level::Debug));

        // Every reader at once
        logger.log(&record(Level::Error, Some("p2p"), "both"));
        let mut all = Vec::new();
        let sent = logger.stream_deliver_all(&mut |id, frame| {
            all.push((id, String::from_utf8(frame.to_vec()).unwrap()));
            Sent::Yes
        });
        assert_eq!(sent, 2);
        assert_eq!(
            all,
            [(1, "error p2p: both".to_string()), (2, "both".to_string())]
        );

        // A reader that does not read: the node holds its capacity and no
        // more, and the reader is told what it missed, in its format
        for i in 0..(crate::log::stream::CAPACITY_FRAMES + 50) {
            logger.log(&record(Level::Error, Some("p2p"), &format!("r{i}")));
        }
        let stats = logger.stream_stats();
        assert_eq!(stats[&2], (crate::log::stream::CAPACITY_FRAMES + 1, 50));
        let got = take(2);
        assert_eq!(got.len(), crate::log::stream::CAPACITY_FRAMES + 1);
        assert_eq!(got[0], "r0");
        assert_eq!(
            got.last().unwrap(),
            "50 log records dropped: this reader is slow"
        );
        let got = take(1);
        assert_eq!(
            got.last().unwrap(),
            "warning log: 50 log records dropped: this reader is slow"
        );

        // Gone: nothing is kept for it, nothing is wanted for it
        logger.stream_close(1);
        logger.stream_close(2);
        logger.log(&record(Level::Error, Some("p2p"), "nobody"));
        assert!(take(1).is_empty());
        assert_eq!(logger.least_wanted(), None);
        assert!(logger.stream_stats().is_empty());
    }
}
