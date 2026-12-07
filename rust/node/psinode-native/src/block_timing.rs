//! Benchmark instrumentation (branch `claude/bench-block-finalize` only; not
//! part of the node): where the chain thread's time goes for a block.
//!
//! Off unless the environment variable `PSINODE_BLOCK_TIMING` names a file.
//! Then every call of [`emit`] appends one line to it:
//!
//! ```text
//! kind=produced block=12 trx=100 bytes=23456 total_ns=... name=ns/count ...
//! ```
//!
//! `name=ns/count`: the time spent inside scopes of that name on this
//! thread since the last line, and how many times one was entered. Scopes
//! nest; a nested scope's time is also in the scope around it (the names
//! say which: `wr.*` is inside `write_revision`, `fin.*` inside
//! `finish_block`).

use std::cell::RefCell;
use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

fn sink() -> Option<&'static Mutex<std::fs::File>> {
    static SINK: OnceLock<Option<Mutex<std::fs::File>>> = OnceLock::new();
    SINK.get_or_init(|| {
        let path = std::env::var_os("PSINODE_BLOCK_TIMING")?;
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .ok()
            .map(Mutex::new)
    })
    .as_ref()
}

pub fn enabled() -> bool {
    sink().is_some()
}

#[derive(Default)]
struct State {
    phases: Vec<(&'static str, u64, u64)>,
    meta: String,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

pub struct Scope {
    name: &'static str,
    start: Option<Instant>,
}

/// Times from here to the drop of the result, under `name`.
pub fn scope(name: &'static str) -> Scope {
    Scope {
        name,
        start: enabled().then(Instant::now),
    }
}

pub fn add(name: &'static str, ns: u64) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        match s.phases.iter_mut().find(|p| p.0 == name) {
            Some(p) => {
                p.1 += ns;
                p.2 += 1;
            }
            None => s.phases.push((name, ns, 1)),
        }
    });
}

impl Drop for Scope {
    fn drop(&mut self) {
        if let Some(start) = self.start {
            add(self.name, start.elapsed().as_nanos() as u64);
        }
    }
}

/// What the next line says about its block.
pub fn meta(kind: &str, block: u32, transactions: usize, bytes: usize) {
    if enabled() {
        STATE.with(|s| {
            s.borrow_mut().meta = format!("kind={kind} block={block} trx={transactions} bytes={bytes}")
        });
    }
}

/// Writes the line and starts over.
pub fn emit() {
    let Some(sink) = sink() else { return };
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let mut line = std::mem::take(&mut s.meta);
        for (name, ns, count) in s.phases.drain(..) {
            line.push_str(&format!(" {name}={ns}/{count}"));
        }
        line.push('\n');
        if let Ok(mut file) = sink.lock() {
            let _ = file.write_all(line.as_bytes());
        }
    });
}
