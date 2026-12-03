//! A small logging core: the configured loggers, fed records.
//!
//! This stands where Boost.Log's core and sinks stand in the C++. It does
//! what the stock configuration and the tests need and is honest about the
//! rest:
//!
//! | Sink | C++ | Here |
//! |---|---|---|
//! | `console` | `std::clog`, flushed after every record | standard error, the same |
//! | `file` | Boost's `text_file_backend`: file name patterns, rotation by size and time, a collector that keeps `maxFiles` / `maxSize` | appends to `filename` when it has no `%` pattern; no rotation, no collection. A pattern is refused when the logger starts |
//! | `local` | a datagram to a unix socket for each record | the same |
//! | `pipe` | `/bin/sh -c command` in the database directory, fed the records | the same, except that a command that exits is not restarted (neither is it in the C++) |
//!
//! A record is written with a newline after it unless its text already
//! ends with one (Boost's default, `auto_newline_mode::insert_if_missing`);
//! the `local` and `pipe` sinks get the text as it is.

use super::config::{Backend, Config, SinkConfig};
use super::{LogError, Record};
use std::io::Write;
use std::path::Path;

trait Sink: Send {
    fn consume(&mut self, text: &[u8]);
}

struct Console;

impl Sink for Console {
    fn consume(&mut self, text: &[u8]) {
        let stderr = std::io::stderr();
        let mut out = stderr.lock();
        let _ = out.write_all(text);
        if text.last() != Some(&b'\n') {
            let _ = out.write_all(b"\n");
        }
        let _ = out.flush();
    }
}

struct File {
    file: std::fs::File,
    flush: bool,
}

impl Sink for File {
    fn consume(&mut self, text: &[u8]) {
        let _ = self.file.write_all(text);
        if text.last() != Some(&b'\n') {
            let _ = self.file.write_all(b"\n");
        }
        if self.flush {
            let _ = self.file.flush();
        }
    }
}

struct Local(std::os::unix::net::UnixDatagram);

impl Sink for Local {
    fn consume(&mut self, text: &[u8]) {
        let _ = self.0.send(text);
    }
}

struct Pipe {
    child: std::process::Child,
}

impl Sink for Pipe {
    fn consume(&mut self, text: &[u8]) {
        if let Some(stdin) = self.child.stdin.as_mut() {
            let _ = stdin.write_all(text);
            let _ = stdin.flush();
        }
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        // Closing its input ends a well-behaved command; give it a moment
        // and then stop it, as the C++ does when a logger is replaced.
        drop(self.child.stdin.take());
        for _ in 0..10 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn make_sink(config: &SinkConfig, root: &Path) -> Result<Box<dyn Sink>, LogError> {
    Ok(match &config.backend {
        Backend::Console => Box::new(Console),
        Backend::File(file) => {
            let name = file.filename.to_string_lossy();
            if name.is_empty() {
                return Err(LogError("file logger: no filename".into()));
            }
            if name.contains('%') {
                return Err(LogError(format!(
                    "file logger: file name patterns are not supported yet: {name}"
                )));
            }
            // Boost's text_file_backend makes the directories of the file
            // when it opens it; a node's first start configures its loggers
            // before its database directory exists.
            if let Some(parent) = file.filename.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let opened = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&file.filename)
                .map_err(|e| LogError(format!("{name}: {e}")))?;
            Box::new(File {
                file: opened,
                flush: file.flush,
            })
        }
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
            Box::new(Pipe { child })
        }
    })
}

/// The loggers of a process
pub struct Core {
    sinks: Vec<(SinkConfig, Box<dyn Sink>)>,
}

impl Core {
    /// Starts every logger of `config`. `root` is the database directory:
    /// where a `pipe` command runs.
    pub fn new(config: &Config, root: &Path) -> Result<Core, LogError> {
        let mut sinks = Vec::new();
        for sink in config.sinks.values() {
            sinks.push((sink.clone(), make_sink(sink, root)?));
        }
        Ok(Core { sinks })
    }

    /// Whether any logger takes records (C++ `set_logging_enabled`)
    pub fn enabled(&self) -> bool {
        !self.sinks.is_empty()
    }

    /// Gives the record to every logger whose filter it passes
    pub fn log(&mut self, record: &Record) {
        for (config, sink) in &mut self.sinks {
            if config.filter.as_ref().is_some_and(|f| !f.passes(record)) {
                continue;
            }
            let text = match &config.format {
                Some(format) => format.format(record),
                // No format: the message as it is
                None => record.str("Message").unwrap_or_default().to_vec(),
            };
            sink.consume(&text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::Level;

    #[test]
    fn file_and_pipe() {
        let dir = std::env::temp_dir().join(format!("psinode-rs-prover-logcore-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let config = Config::from_options(
            [
                ("logger.f.filename", "out.log"),
                ("logger.f.filter", "Severity >= warning"),
                ("logger.f.format", "{Severity}: {Message}"),
                ("logger.f.type", "file"),
                ("logger.p.command", "cat > piped.log"),
                ("logger.p.format", "{Message};"),
                ("logger.p.type", "pipe"),
            ],
            &dir,
        )
        .unwrap();
        {
            let mut core = Core::new(&config, &dir).unwrap();
            assert!(core.enabled());
            core.log(&Record::empty().with("Message", "one").with("Severity", Level::Info));
            core.log(&Record::empty().with("Message", "two").with("Severity", Level::Error));
            core.log(&Record::empty().with("Message", "three\n").with("Severity", Level::Critical));
        }
        assert_eq!(std::fs::read_to_string(dir.join("out.log")).unwrap(), "error: two\ncritical: three \n");
        assert_eq!(std::fs::read_to_string(dir.join("piped.log")).unwrap(), "one;two;three ;");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
