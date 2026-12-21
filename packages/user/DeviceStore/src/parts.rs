//! A FILE THAT ONLY GROWS, KEPT AS PARTS. Storing costs by the byte: kept
//! as one file, the thousandth thing added would pay for the nine hundred
//! and ninety-nine before it. So it is kept as parts 0, 1, 2… (files of
//! their own), and only the last one is ever stored again.
//!
//! A part is FULL once what it holds, before sealing, is [`FULL`] bytes or
//! more (its [`Store`] says so; a store may also say it of a part that was
//! full once and was stored again with less in it). Nothing is ever added
//! to a full part: the next thing starts the part after it. Reader and
//! writer judge "full" the same way, from the part itself, so nothing else
//! has to be kept:
//!
//!   - a writer reads its last part, adds to it (or starts the next when it
//!     is full) and stores that one part;
//!   - a reader keeps the parts it has read. A full part is never asked
//!     for again. Of the rest only ONE part can say whether anything
//!     changed ([`asked`]): the kept part that was not full, or the part
//!     after the last full one. Its CONTENT ID is asked first, which costs
//!     no fetch: the same id as kept, or no such part where none is kept,
//!     and nothing is fetched at all ([`unchanged`]).
//!   - where that id is another, [`read`] fetches that part, AND READS ON:
//!     for as long as the part it fetched is full it fetches the one after
//!     it, a fetch a part, until one is not full or there is none. What was
//!     added since may be more than one part, and no id is asked for on
//!     the way.
//!
//! No host and no key here: where a part is kept, what its content id is
//! and how it is sealed is the [`Store`]'s.
//!
//! (Lifted from Teams' `client-plugin/src/parts.rs`, with the content id
//! added.)

use psibase_client_plugin::{Error, Result};

/// A part holding this many bytes or more (before sealing) is full.
pub const FULL: usize = 8 * 1024;
/// The most parts that are read of one file.
pub const MOST: usize = 2048;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part<T, I> {
    pub what: T,
    /// The content id the part was read or stored with.
    pub id: I,
    pub full: bool,
}

/// Where the parts of one file are kept.
#[allow(async_fn_in_trait)]
pub trait Store {
    type What: Clone;
    /// A part's content id: equal ids, equal content.
    type Id: Clone + PartialEq;
    /// The content id part `n` has now, WITHOUT fetching the part. None: there is no such part.
    async fn id(&self, n: usize) -> Result<Option<Self::Id>>;
    /// Part `n`, its content id and whether it is full. None: there is no such part.
    async fn get(&self, n: usize) -> Result<Option<(Self::What, Self::Id, bool)>>;
    /// Stores part `n`. The answer: its content id, and whether it is full.
    async fn put(&self, n: usize, what: &Self::What) -> Result<(Self::Id, bool)>;
}

/// The full parts at the front of `held`: what is never asked for again.
fn settled<T, I>(held: &[Part<T, I>]) -> usize {
    held.iter().take_while(|part| part.full).count()
}

/// The number of the ONE part whose content id says whether the file
/// changed since `held` was read: the first kept part that is not full, or
/// the part after the last full one. (So a caller with many files can ask
/// for all those ids in one request.)
pub fn asked<T, I>(held: &[Part<T, I>]) -> usize {
    settled(held)
}

/// Whether the file is still as `held`, given the content id that part
/// [`asked`] has now (None: there is no such part).
pub fn unchanged<T, I: PartialEq>(held: &[Part<T, I>], now: Option<&I>) -> bool {
    match (held.get(settled(held)), now) {
        (Some(kept), Some(id)) => kept.id == *id,
        // Every kept part is full and there is no part after them. (With
        // nothing kept: there is no file.)
        (None, None) => true,
        _ => false,
    }
}

/// The parts of a file as they are now, given what was `held` of them.
pub async fn read<S: Store>(
    store: &S,
    held: &[Part<S::What, S::Id>],
) -> Result<Vec<Part<S::What, S::Id>>> {
    let n = settled(held);
    // A kept part that was not full: only its id is asked for first.
    if let Some(kept) = held.get(n) {
        if store.id(n).await?.as_ref() == Some(&kept.id) {
            return Ok(held[..=n].to_vec());
        }
    }
    let mut parts = held[..n].to_vec();
    while parts.len() < MOST {
        let Some((what, id, full)) = store.get(parts.len()).await? else {
            break;
        };
        parts.push(Part { what, id, full });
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
    mut parts: Vec<Part<S::What, S::Id>>,
    fresh: S::What,
    change: impl FnOnce(&mut S::What) -> Result<()>,
) -> Result<Vec<Part<S::What, S::Id>>> {
    let (n, mut what) = match parts.last() {
        Some(last) if !last.full => (parts.len() - 1, last.what.clone()),
        _ => (parts.len(), fresh),
    };
    if n >= MOST {
        return Err(Error::new(
            "there is no room left here for more: older parts cannot be put away yet",
        ));
    }
    change(&mut what)?;
    let (id, full) = store.put(n, &what).await?;
    parts.truncate(n);
    parts.push(Part { what, id, full });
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

    type Words = Vec<String>;
    type Kept = Part<Words, u64>;

    /// Parts in memory: each a list of words, holding as many bytes as its
    /// words have. A part's content id is the number of the storing that
    /// wrote it (so two storings never share one, and nothing is hashed).
    #[derive(Default)]
    struct Memory {
        parts: RefCell<Vec<(Words, u64)>>,
        /// The parts fetched, in order.
        fetched: RefCell<Vec<usize>>,
        /// The parts whose id was asked for, in order.
        ids: RefCell<Vec<usize>>,
        /// The bytes of each storing.
        stored: RefCell<Vec<usize>>,
        storings: Cell<u64>,
    }
    fn size(words: &[String]) -> usize {
        words.iter().map(String::len).sum()
    }
    impl Store for Memory {
        type What = Words;
        type Id = u64;
        async fn id(&self, n: usize) -> Result<Option<u64>> {
            self.ids.borrow_mut().push(n);
            Ok(self.parts.borrow().get(n).map(|(_, id)| *id))
        }
        async fn get(&self, n: usize) -> Result<Option<(Words, u64, bool)>> {
            self.fetched.borrow_mut().push(n);
            Ok(self
                .parts
                .borrow()
                .get(n)
                .map(|(words, id)| (words.clone(), *id, size(words) >= FULL)))
        }
        async fn put(&self, n: usize, what: &Words) -> Result<(u64, bool)> {
            let mut parts = self.parts.borrow_mut();
            assert!(n <= parts.len(), "a part is stored after the one before it");
            self.storings.set(self.storings.get() + 1);
            let id = self.storings.get();
            parts.truncate(n);
            parts.push((what.clone(), id));
            self.stored.borrow_mut().push(size(what));
            Ok((id, size(what) >= FULL))
        }
    }
    impl Memory {
        fn forget_asks(&self) {
            self.fetched.borrow_mut().clear();
            self.ids.borrow_mut().clear();
        }
    }
    const WORDS: usize = 100;
    fn word(i: usize) -> String {
        format!("{i:0>WORDS$}")
    }
    fn say(memory: &Memory, held: &[Kept], i: usize) -> Vec<Kept> {
        let parts = now(read(memory, held)).unwrap();
        now(write(memory, parts, Vec::new(), |part| {
            Ok(part.push(word(i)))
        }))
        .unwrap()
    }
    fn all(parts: &[Kept]) -> Vec<String> {
        parts.iter().flat_map(|part| part.what.clone()).collect()
    }
    /// A file of `count` things said, and what somebody who read it all holds.
    fn file(count: usize) -> (Memory, Vec<Kept>) {
        let memory = Memory::default();
        let mut written = Vec::new();
        for i in 0..count {
            written = say(&memory, &written, i);
        }
        let held = now(read(&memory, &[])).unwrap();
        memory.forget_asks();
        (memory, held)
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

    /// 500 words of 100 bytes: parts of 82 words (8200 bytes, the first size at or over FULL), so six
    /// full parts (0 to 5) and part 6 with the 8 words left.
    #[test]
    fn nothing_new_fetches_nothing_and_asks_for_one_id() {
        let (memory, held) = file(500);
        assert_eq!(held.len(), 7);
        assert!(!held[6].full);
        assert_eq!(asked(&held), 6);
        let again = now(read(&memory, &held)).unwrap();
        assert_eq!(again, held);
        assert_eq!(*memory.ids.borrow(), [6], "the ids asked for");
        assert_eq!(
            *memory.fetched.borrow(),
            [] as [usize; 0],
            "the parts fetched"
        );
    }

    #[test]
    fn one_thing_more_fetches_the_one_part_it_is_in() {
        let (memory, held) = file(500);
        let written = say(&memory, &held, 500);
        memory.forget_asks();
        let again = now(read(&memory, &held)).unwrap();
        assert_eq!(all(&again), (0..=500).map(word).collect::<Vec<_>>());
        assert_eq!(again, written);
        assert_eq!(*memory.ids.borrow(), [6], "the ids asked for");
        assert_eq!(*memory.fetched.borrow(), [6], "the parts fetched");
    }

    /// 492 words: six parts of 82, all full, and no seventh.
    #[test]
    fn what_is_said_after_a_part_filled_is_found_by_a_reader_who_held_it_full() {
        let (memory, held) = file(492);
        assert_eq!(held.len(), 6);
        assert!(held[5].full);
        assert_eq!(asked(&held), 6);
        // Nothing more yet: the part after the last full one is looked for, and is not there.
        assert_eq!(now(read(&memory, &held)).unwrap(), held);
        assert_eq!(*memory.fetched.borrow(), [6]);
        say(&memory, &held, 492);
        memory.forget_asks();
        let again = now(read(&memory, &held)).unwrap();
        assert_eq!(again.len(), 7);
        assert_eq!(all(&again).last(), Some(&word(492)));
        assert_eq!(*memory.fetched.borrow(), [6], "the parts fetched");
    }

    #[test]
    fn the_one_id_says_whether_the_file_changed() {
        // The last part is not full: it is unchanged while its id is the kept one.
        let (memory, held) = file(500);
        let id_then = held[6].id;
        assert!(unchanged(&held, Some(&id_then)));
        say(&memory, &held, 500);
        let id_now = memory.parts.borrow()[6].1;
        assert_ne!(id_now, id_then);
        assert!(!unchanged(&held, Some(&id_now)));
        // (The part is gone: changed.)
        assert!(!unchanged(&held, None));
        // Every part is full: unchanged while there is no part after them.
        let (_, full) = file(492);
        assert!(unchanged(&full, None));
        assert!(!unchanged(&full, Some(&7)));
        // Nothing kept: unchanged only where there is no file.
        assert!(unchanged(&[] as &[Kept], None));
        assert!(!unchanged(&[] as &[Kept], Some(&1)));
        assert_eq!(asked(&[] as &[Kept]), 0);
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

    #[test]
    fn no_more_than_the_most_parts_are_written() {
        struct Never;
        impl Store for Never {
            type What = ();
            type Id = ();
            async fn id(&self, _: usize) -> Result<Option<()>> {
                panic!("no id is asked for")
            }
            async fn get(&self, _: usize) -> Result<Option<((), (), bool)>> {
                panic!("nothing is fetched")
            }
            async fn put(&self, _: usize, _: &()) -> Result<((), bool)> {
                panic!("nothing is stored")
            }
        }
        let full = vec![
            Part {
                what: (),
                id: (),
                full: true
            };
            MOST
        ];
        assert!(now(write(&Never, full, (), |_| Ok(()))).is_err());
    }
}
