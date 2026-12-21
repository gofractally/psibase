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
//!     is full) and stores that one part. It is the LAST part it holds, and
//!     it never goes back to one before it;
//!   - a reader keeps the parts it has read. Only ONE part can say whether
//!     anything was added ([`asked`]): the last kept part where it is not
//!     full, or the part after it where it is. Its CONTENT ID is asked
//!     first, which costs no fetch: the same id as kept, or no such part
//!     where none is kept, and nothing is fetched at all ([`unchanged`]).
//!   - where that id is another, [`read`] fetches that part, AND READS ON:
//!     for as long as the part it fetched is full it fetches the one after
//!     it, a fetch a part, until one is not full or there is none. What was
//!     added since may be more than one part, and no id is asked for on
//!     the way.
//!
//! A PART THAT IS NOT FULL DOES NOT END WHAT IS KEPT OF A FILE. One can
//! come to lie before the last: two writers stored one part at the same
//! moment, and the one that had not filled it came second, after the other
//! had begun the next; or a storing that filled a part was undone after
//! the next was begun. Such a part is kept as it is: nothing is added to
//! it, and it is not asked about, FOR AS LONG AS THE PARTS AFTER IT ARE
//! THERE. Where they are there no more it is the last part again, and
//! [`read`] asks about it before a writer adds to it: a writer that had
//! not seen the parts after it may have added to it meanwhile. But a READ
//! BY NUMBER cannot tell such a part from the file's end, so [`read`]
//! ends at the first part it FETCHES that is not full. A caller that has
//! a list of the parts there are reads those the list has by itself, and
//! hands them here as what is kept.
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

/// The parts of `held` that are not asked about again: every one but a
/// last part that is not full. (One before the last that is not full is
/// among them.)
fn settled<T, I>(held: &[Part<T, I>]) -> usize {
    match held.last() {
        Some(last) if !last.full => held.len() - 1,
        _ => held.len(),
    }
}

/// The number of the ONE part whose content id says whether anything was
/// added to the file since `held` was read: the last kept part where it is
/// not full, or the part after it. (So a caller with many files can ask
/// for all those ids in one request.)
pub fn asked<T, I>(held: &[Part<T, I>]) -> usize {
    settled(held)
}

/// Whether the file is still as `held`, given the content id that part
/// [`asked`] has now (None: there is no such part).
pub fn unchanged<T, I: PartialEq>(held: &[Part<T, I>], now: Option<&I>) -> bool {
    match (held.get(settled(held)), now) {
        (Some(kept), Some(id)) => kept.id == *id,
        // The last kept part is full and there is no part after it. (With
        // nothing kept: there is no file.)
        (None, None) => true,
        _ => false,
    }
}

/// The parts of a file as they are now, given what was `held` of them:
/// the parts before the last kept one as they are held (also one that is
/// not full), and from the one [`asked`] on what the store has.
///
/// WHAT IS ANSWERED NEVER ENDS IN A PART THAT IS NOT FULL AND WAS ONLY
/// HELD: its last part is one the store was just asked about, or is full,
/// so a writer adds to nothing it did not look at. Where the last kept
/// part is another now and NOTHING is in its place (the storing that began
/// it was undone), the part before it is the last; where that one is not
/// full it is asked about in its turn, and so on.
pub async fn read<S: Store>(
    store: &S,
    held: &[Part<S::What, S::Id>],
) -> Result<Vec<Part<S::What, S::Id>>> {
    let mut parts = held.to_vec();
    loop {
        // The last part is not full: only its id is asked for first.
        if let Some(kept) = parts.last().filter(|kept| !kept.full) {
            let n = parts.len() - 1;
            if store.id(n).await?.as_ref() == Some(&kept.id) {
                return Ok(parts);
            }
            parts.truncate(n);
        }
        // What the store has from there on: a part, and for as long as one is full the part after it.
        let from = parts.len();
        while parts.len() < MOST {
            let Some((what, id, full)) = store.get(parts.len()).await? else {
                break;
            };
            parts.push(Part { what, id, full });
            if !full {
                break;
            }
        }
        // (Nothing was there, and what is left ends in a part that is not full: that one is asked about.)
        if parts.len() > from || !parts.last().is_some_and(|last| !last.full) {
            return Ok(parts);
        }
    }
}

/// Changes the file whose parts (just read) are `parts`: `change` is given
/// the last part, or `fresh` when there is none or the last one is full,
/// and that one part is stored. (The LAST part: a part before it that is
/// not full is not gone back to.)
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
            // (Any part can be stored again; the parts after it stay.)
            match parts.get_mut(n) {
                Some(part) => *part = (what.clone(), id),
                None => parts.push((what.clone(), id)),
            }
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

    /// The file of `count` things said, after a storing of part `n` that came late put it back as
    /// it was one word before it filled; and what somebody holds who read every part there is (by
    /// a list of them: by number nobody reads past a part that is not full).
    fn file_with_a_part_put_back(count: usize, n: usize) -> (Memory, Vec<Kept>) {
        let (memory, mut held) = file(count);
        let mut what = held[n].what.clone();
        what.pop();
        let (id, full) = now(memory.put(n, &what)).unwrap();
        assert!(!full && n + 1 < held.len());
        held[n] = Part { what, id, full };
        (memory, held)
    }

    /// 170 words: parts 0 and 1 of 82, part 2 with the 6 left. Part 1 was put back with 81.
    #[test]
    fn a_part_that_is_not_full_before_the_last_does_not_end_what_is_kept() {
        let (memory, held) = file_with_a_part_put_back(170, 1);
        // The one part asked about is the last.
        assert_eq!(asked(&held), 2);
        assert!(unchanged(&held, Some(&held[2].id)));
        // Nothing new: one id, no fetch, and every kept part is still kept.
        let again = now(read(&memory, &held)).unwrap();
        assert_eq!(again, held);
        assert_eq!(*memory.ids.borrow(), [2], "the ids asked for");
        assert_eq!(
            *memory.fetched.borrow(),
            [] as [usize; 0],
            "the parts fetched"
        );
    }

    #[test]
    fn what_is_said_next_goes_to_the_last_part_and_not_back_to_one_that_is_not_full() {
        let (memory, held) = file_with_a_part_put_back(170, 1);
        let written = say(&memory, &held, 170);
        // What is stored: the parts before the last as they were, and the last with the thing said.
        let mut last = held[2].what.clone();
        last.push(word(170));
        let stored: Vec<Words> = memory
            .parts
            .borrow()
            .iter()
            .map(|part| part.0.clone())
            .collect();
        assert_eq!(
            stored,
            [held[0].what.clone(), held[1].what.clone(), last.clone()]
        );
        // What the writer holds: the same, with the id of its storing.
        let mut expected = held.clone();
        expected[2] = Part {
            what: last,
            id: memory.parts.borrow()[2].1,
            full: false,
        };
        assert_eq!(written, expected);
        // Somebody who held the file before it was said reads the last part again, and keeps the
        // part that is not full as they held it.
        assert_eq!(now(read(&memory, &held)).unwrap(), written);
    }

    /// 246 words: three full parts of 82 and no fourth. Part 1 was put back with 81.
    #[test]
    fn after_a_full_last_part_the_next_is_looked_for_whatever_lies_before_it() {
        let (memory, held) = file_with_a_part_put_back(246, 1);
        assert_eq!(asked(&held), 3);
        assert!(unchanged(&held, None));
        // Nothing more yet: the part after the last is looked for, and is not there.
        assert_eq!(now(read(&memory, &held)).unwrap(), held);
        assert_eq!(*memory.fetched.borrow(), [3], "the parts fetched");
        // What is said next begins the part after the last.
        let written = say(&memory, &held, 246);
        let mut expected = held.clone();
        expected.push(Part {
            what: vec![word(246)],
            id: memory.parts.borrow().last().unwrap().1,
            full: false,
        });
        assert_eq!(written, expected);
    }

    /// 170 words: parts 0 and 1 of 82, part 2 with the 6 left. Part 1 was put back with 80. THEN
    /// PART 2 IS THERE NO MORE (the storing that began it was undone), and a writer who had not seen
    /// it, and holds the file up to part 1, says one thing more: it goes into part 1.
    #[test]
    fn where_the_last_part_is_there_no_more_the_one_before_it_is_asked_about_before_it_is_added_to()
    {
        let (memory, mut held) = file_with_a_part_put_back(170, 1);
        // (One word less still, so that one thing more does not fill it.)
        let mut what = held[1].what.clone();
        what.pop();
        let (id, full) = now(memory.put(1, &what)).unwrap();
        held[1] = Part { what, id, full };
        memory.parts.borrow_mut().pop();
        say(&memory, &held[..2], 900);
        memory.forget_asks();
        // WHAT IS SAID NEXT by whoever held all three is added to part 1 AS THE STORE HAS IT: the other
        // writer's word stays.
        let written = say(&memory, &held, 170);
        let mut expected = held[1].what.clone();
        expected.extend([word(900), word(170)]);
        assert_eq!(
            (written.len(), memory.parts.borrow()[1].0.clone()),
            (2, expected)
        );
        // The last part held was asked about and looked for: there is none. The one before it is the
        // last now, and is not full: IT WAS ASKED ABOUT TOO, and fetched, being another than is held.
        assert_eq!(
            (memory.ids.borrow().clone(), memory.fetched.borrow().clone()),
            (vec![2, 1], vec![2, 1])
        );
    }

    /// The same file, with part 1 put back with 81 and nobody adding to it: it is as it is held.
    #[test]
    fn where_the_last_part_is_there_no_more_and_the_one_before_it_is_as_held_one_id_more_is_asked()
    {
        let (memory, held) = file_with_a_part_put_back(170, 1);
        memory.parts.borrow_mut().pop();
        memory.forget_asks();
        let again = now(read(&memory, &held)).unwrap();
        assert_eq!(
            (
                again,
                memory.ids.borrow().clone(),
                memory.fetched.borrow().clone()
            ),
            (held[..2].to_vec(), vec![2, 1], vec![2])
        );
    }

    /// 90 words: part 0 of 82, full, and part 1 with the 8 left, which is there no more.
    #[test]
    fn where_the_last_part_is_there_no_more_after_a_full_one_nothing_else_is_asked() {
        let (memory, held) = file(90);
        memory.parts.borrow_mut().pop();
        let again = now(read(&memory, &held)).unwrap();
        assert_eq!(
            (
                again,
                memory.ids.borrow().clone(),
                memory.fetched.borrow().clone()
            ),
            (held[..1].to_vec(), vec![1], vec![1])
        );
    }

    /// (No list here: by number a part that is not full is where a read ends.)
    #[test]
    fn a_read_by_number_from_nothing_ends_at_the_first_part_that_is_not_full() {
        let (memory, held) = file_with_a_part_put_back(170, 1);
        assert_eq!(now(read(&memory, &[])).unwrap(), held[..2]);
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
