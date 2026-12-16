//! A FILE THAT ONLY GROWS, KEPT AS PARTS. What a member said in a team is
//! stored again each time they say something more, and storing costs by
//! the byte: kept as one file, the thousandth message would pay for the
//! nine hundred and ninety-nine before it. So it is kept as parts 0, 1, 2…
//! (files of their own), and only the last one is ever stored again.
//!
//! A part is FULL once what it holds, before sealing, is [`FULL`] bytes or
//! more (its [`Store`] says so; a store may also say it of a part that was
//! full once and was stored again with less in it). Nothing is ever added
//! to a full part: the next thing said starts the part after it. Reader and
//! writer judge "full" the same way, from the part itself, so nothing else
//! has to be kept:
//!
//!   - a writer reads its last part, adds to it (or starts the next when it
//!     is full) and stores that one part;
//!   - a reader keeps the full parts it has read and reads only from the
//!     first one that was not full; after a full one it looks for the next.
//!
//! No host and no key here: where a part is kept and how it is sealed is
//! the [`Store`]'s.

use psibase_client_plugin::{Error, Result};

/// A part holding this many bytes or more (before sealing) is full.
pub const FULL: usize = 8 * 1024;
/// The most parts that are read of one file.
pub const MOST: usize = 2048;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part<T> {
    pub what: T,
    pub full: bool,
}

/// Where the parts of one file are kept.
#[allow(async_fn_in_trait)]
pub trait Store {
    type What: Clone;
    /// Part `n` and whether it is full. None: there is no such part.
    async fn get(&self, n: usize) -> Result<Option<(Self::What, bool)>>;
    /// Stores part `n`. The answer: whether it is full.
    async fn put(&self, n: usize, what: &Self::What) -> Result<bool>;
}

/// The parts of a file as they are now, given what was `held` of them.
pub async fn read<S: Store>(store: &S, held: &[Part<S::What>]) -> Result<Vec<Part<S::What>>> {
    let mut parts: Vec<Part<S::What>> = held.iter().take_while(|part| part.full).cloned().collect();
    while parts.len() < MOST {
        let Some((what, full)) = store.get(parts.len()).await? else {
            break;
        };
        parts.push(Part { what, full });
        if !full {
            break;
        }
    }
    Ok(parts)
}

/// Changes the file whose parts (just read) are `parts`: `change` is given
/// the last part, or `fresh` when there is none or the last one is full,
/// and that one part is stored.
pub async fn write<S: Store>(
    store: &S,
    mut parts: Vec<Part<S::What>>,
    fresh: S::What,
    change: impl FnOnce(&mut S::What) -> Result<()>,
) -> Result<Vec<Part<S::What>>> {
    let (n, mut what) = match parts.last() {
        Some(last) if !last.full => (parts.len() - 1, last.what.clone()),
        _ => (parts.len(), fresh),
    };
    if n >= MOST {
        return Err(Error::new(
            "there is no room left here for more: older messages cannot be put away yet",
        ));
    }
    change(&mut what)?;
    let full = store.put(n, &what).await?;
    parts.truncate(n);
    parts.push(Part { what, full });
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    /// (Nothing here ever waits: one poll answers.)
    fn now<T>(future: impl Future<Output = T>) -> T {
        match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("a store in memory never waits"),
        }
    }

    /// Parts in memory: each a list of words, holding as many bytes as its words have.
    #[derive(Default)]
    struct Memory {
        parts: RefCell<Vec<Vec<String>>>,
        read: Cell<usize>,
        stored: RefCell<Vec<usize>>,
    }
    fn size(words: &[String]) -> usize {
        words.iter().map(String::len).sum()
    }
    impl Store for Memory {
        type What = Vec<String>;
        async fn get(&self, n: usize) -> Result<Option<(Vec<String>, bool)>> {
            self.read.set(self.read.get() + 1);
            Ok(self
                .parts
                .borrow()
                .get(n)
                .map(|words| (words.clone(), size(words) >= FULL)))
        }
        async fn put(&self, n: usize, what: &Vec<String>) -> Result<bool> {
            let mut parts = self.parts.borrow_mut();
            assert!(n <= parts.len(), "a part is stored after the one before it");
            parts.truncate(n + 1);
            if n == parts.len() {
                parts.push(Vec::new());
            }
            parts[n] = what.clone();
            self.stored.borrow_mut().push(size(what));
            Ok(size(what) >= FULL)
        }
    }
    const WORDS: usize = 100;
    fn word(i: usize) -> String {
        format!("{i:0>WORDS$}")
    }
    fn say(memory: &Memory, held: &[Part<Vec<String>>], i: usize) -> Vec<Part<Vec<String>>> {
        let parts = now(read(memory, held)).unwrap();
        now(write(memory, parts, Vec::new(), |part| {
            Ok(part.push(word(i)))
        }))
        .unwrap()
    }
    fn all(parts: &[Part<Vec<String>>]) -> Vec<String> {
        parts.iter().flat_map(|part| part.what.clone()).collect()
    }

    #[test]
    fn the_thousandth_thing_said_stores_no_more_than_the_first_hundred_did() {
        let memory = Memory::default();
        let mut held = Vec::new();
        for i in 0..1000 {
            held = say(&memory, &held, i);
        }
        // Whatever was said before, one storing holds less than a full part and the thing said.
        let stored = memory.stored.borrow();
        assert_eq!(stored.len(), 1000);
        assert!(
            stored.iter().all(|bytes| *bytes < FULL + WORDS),
            "the biggest storing was {} bytes",
            stored.iter().max().unwrap()
        );
        // And everything said is there, in the order it was said, for somebody who reads from nothing.
        let read_new = now(read(&memory, &[])).unwrap();
        assert_eq!(all(&read_new), (0..1000).map(word).collect::<Vec<_>>());
        assert_eq!(read_new, held);
        // (Every part but the last is full, and no full part was stored again: each storing is a part's last.)
        assert!(read_new[..read_new.len() - 1]
            .iter()
            .all(|part| part.full && size(&part.what) < FULL + WORDS));
    }

    #[test]
    fn a_reader_who_holds_the_full_parts_reads_only_what_can_have_changed() {
        let memory = Memory::default();
        let mut written = Vec::new();
        for i in 0..500 {
            written = say(&memory, &written, i);
        }
        let held = now(read(&memory, &[])).unwrap();
        assert!(held.len() > 3);
        written = say(&memory, &written, 500);
        memory.read.set(0);
        let again = now(read(&memory, &held)).unwrap();
        assert_eq!(all(&again), (0..=500).map(word).collect::<Vec<_>>());
        assert!(
            memory.read.get() <= 2,
            "{} parts were read for one thing more",
            memory.read.get()
        );
        assert_eq!(again, written);
    }

    #[test]
    fn what_is_said_after_a_part_filled_is_found_by_a_reader_who_held_it_full() {
        let memory = Memory::default();
        let mut written = Vec::new();
        let mut i = 0;
        // Until the last part is exactly full: the next thing said starts a part the reader has never seen.
        while written
            .last()
            .is_none_or(|part: &Part<Vec<String>>| !part.full)
        {
            written = say(&memory, &written, i);
            i += 1;
        }
        let held = now(read(&memory, &[])).unwrap();
        assert!(held.last().unwrap().full);
        say(&memory, &written, i);
        let again = now(read(&memory, &held)).unwrap();
        assert_eq!(again.len(), held.len() + 1);
        assert_eq!(all(&again).last(), Some(&word(i)));
    }

    #[test]
    fn a_change_that_is_refused_stores_nothing() {
        let memory = Memory::default();
        let held = say(&memory, &[], 0);
        let refused = now(write(&memory, held.clone(), Vec::new(), |_| {
            Err(Error::new("no"))
        }));
        assert!(refused.is_err());
        assert_eq!(memory.stored.borrow().len(), 1);
        assert_eq!(now(read(&memory, &[])).unwrap(), held);
    }
}
