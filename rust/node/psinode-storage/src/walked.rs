//! C++ `storage::walked` (`storage.hpp`, `psitriStorage.cpp`): what the
//! ordered searches through one tree's changes have found empty.
//!
//! A row removed while its tree's changes are kept aside is still in the
//! tree, with a removal in the changes, and a search through them steps over
//! every removal between the key it starts from and the row it finds. So the
//! search for the first row of a table cost a step for each row taken from
//! the table's front earlier in the block, and taking the first row n times
//! cost n * n / 2 steps.
//!
//! This remembers the stretches of keys a search went through: "there is no
//! row from `from` up to `to`, as the tree and its changes stand". A later
//! search that starts inside a stretch starts at its end, and a search from
//! the top whose bound is inside one goes on below its start. It is the same
//! search from another key and finds the same row; a stretch answers nothing
//! by itself.
//!
//! A search is the search of a range of keys (`psitri_storage.rs`,
//! `seek_merged`): it looks at nothing outside `[lower, upper)`, and what it
//! leaves here is the part of that range it found empty, never more:
//!  - nothing found: `[lower, upper)`;
//!  - a row `k` found from the bottom: `[lower, k)`;
//!  - a row `k` found from the top: from the key after `k` up to `upper`.
//!
//! So an end of a stretch is a row, the end of the tree, or a bound some
//! search was given, and nothing here takes an end for a row: `to` is not
//! part of its stretch, and the search that goes on from it looks at it;
//! `from` is part of it, and the search that goes on below it does not.
//! Stretches made from different ranges may overlap, which those that end
//! at rows cannot: one that is made takes in every one it overlaps
//! (`insert`), since what is empty in two is empty in both
//! together.
//!
//! What keeps a stretch true is the owner's to call (the session that holds
//! the tree and its changes; one of these for each tree):
//!  - a removal cannot put a row into a stretch: nothing;
//!  - a put inside a stretch splits it at the key: [`Walked::put`], BEFORE
//!    the put, so that no stretch says the key is absent however the put
//!    ends;
//!  - rolling the changes back to a mark brings rows back: every stretch
//!    made or changed since the mark goes, [`Walked::rollback`] to a
//!    [`Walked::now`];
//!  - the changes becoming trees (a fold) changes neither what is there nor
//!    what a stretch says: nothing;
//!  - the tree replaced or edited in place, the changes edited without
//!    `put`, the session ended: [`Walked::clear`].
//!
//! Only a search that went far is remembered ([`Walked::remember_after`]), so
//! a tree whose changes hold no removals has no stretches, and its searches
//! and puts pay one test of [`Walked::empty`]. One thread at a time, as the
//! changes.

/// No row in `[from, to)`, or at and after `from` when there is no `to`.
#[derive(Default)]
struct Stretch {
    from: Vec<u8>,
    to: Vec<u8>,
    to_end: bool,
    changed: u64,
    used: u64,
}

/// C++ `storage::walked`.
pub struct Walked {
    /// In key order and apart from each other.
    stretches: Vec<Stretch>,
    clock: u64,
    /// The removals the searches given this stepped over, in all, since it
    /// was made: what remembering is there to keep small. Nothing reads it
    /// but tests and measurements.
    stepped: u64,
    /// A search is remembered once the merged cursor has turned to the tree
    /// this often on its way (about three times for a removed row of the
    /// tree), or has stepped over this many removals (which counts those of
    /// rows that were never in the tree, where the tree may not be turned
    /// to at all), and always when it started from a stretch. (Lowered by
    /// tests.)
    pub remember_after: u32,
    /// At most this many stretches, the longest unused going first. (Lowered
    /// by tests.)
    pub capacity: u32,
}

impl Default for Walked {
    fn default() -> Self {
        Walked {
            stretches: Vec::new(),
            clock: 0,
            stepped: 0,
            remember_after: 32,
            capacity: 16,
        }
    }
}

/// The key after `key` in the order of keys.
fn key_after(key: &[u8]) -> Vec<u8> {
    let mut result = Vec::with_capacity(key.len() + 1);
    result.extend_from_slice(key);
    result.push(0);
    result
}

impl Walked {
    /// No end of a stretch is longer than this: the longest key a tree takes
    /// (the engine's limit), and the key after it. A stretch keeps its ends
    /// until the session ends, and the key a search is asked from has no
    /// limit of its own: a search from a longer key is answered and not
    /// remembered, and a put of a longer key forgets the stretch it is in.
    pub const LONGEST: usize = 1025;

    pub fn empty(&self) -> bool {
        self.stretches.is_empty()
    }
    pub fn size(&self) -> usize {
        self.stretches.len()
    }
    pub fn clear(&mut self) {
        self.stretches.clear();
    }
    /// A search stepped over `removals` of the changes.
    pub fn stepped(&mut self, removals: u32) {
        self.stepped += u64::from(removals);
    }
    /// How many removals the searches given this have stepped over, in all.
    /// (Not undone by [`Self::clear`] or [`Self::rollback`]: it is a count
    /// of work done.)
    pub fn stepped_in_all(&self) -> u64 {
        self.stepped
    }
    /// A point in the order of what was remembered, for [`Self::rollback`].
    pub fn now(&self) -> u64 {
        self.clock
    }
    /// Every stretch made or changed since `point` goes.
    pub fn rollback(&mut self, point: u64) {
        self.stretches.retain(|s| s.changed <= point);
    }

    /// The stretches that begin at or before `key`: how many.
    fn at_or_before(&self, key: &[u8]) -> usize {
        self.stretches.partition_point(|s| s.from.as_slice() <= key)
    }
    /// The stretches that begin before `key`: how many.
    fn before(&self, key: &[u8]) -> usize {
        self.stretches.partition_point(|s| s.from.as_slice() < key)
    }
    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    fn insert(&mut self, mut made: Stretch) {
        // Not kept: the stretches that are there stay, and are as true
        if made.from.len() > Self::LONGEST || made.to.len() > Self::LONGEST {
            return;
        }
        made.changed = self.tick();
        made.used = made.changed;
        // Whatever the new stretch overlaps is part of it now, and where one
        // of those reaches further than the new one, at either end, so does
        // the new one. (An end may be the bound of a search, and a stretch
        // may begin on one side of a bound and end on the other.) What only
        // touches it, ending where it begins or beginning where it ends,
        // stays apart: `forward` and `backward` go from one to the next.
        //
        // The one before, when it reaches into the new one:
        let mut first = self.before(&made.from);
        if first != 0 {
            let before = &self.stretches[first - 1];
            if before.to_end || before.to > made.from {
                first -= 1;
                made.from.clone_from(&before.from);
            }
        }
        // And every one that begins before the new one ends, as that end
        // moves:
        let mut last = first;
        while last < self.stretches.len() && (made.to_end || self.stretches[last].from < made.to) {
            let within = &self.stretches[last];
            if within.to_end {
                made.to_end = true;
                made.to.clear();
            } else if !made.to_end && within.to > made.to {
                made.to.clone_from(&within.to);
            }
            last += 1;
        }
        self.stretches.drain(first..last);
        self.stretches.insert(first, made);
        if self.stretches.len() > self.capacity as usize {
            let oldest = self
                .stretches
                .iter()
                .enumerate()
                .min_by_key(|(_, s)| s.used)
                .map(|(i, _)| i)
                .expect("not empty");
            self.stretches.remove(oldest);
        }
    }

    /// A row is about to be put (or put again) at `key`.
    pub fn put(&mut self, key: &[u8]) {
        // The stretch `key` is in: the last that begins at or before it
        let at = self.at_or_before(key);
        if at == 0 {
            return;
        }
        let at = at - 1;
        if !self.stretches[at].to_end && key >= self.stretches[at].to.as_slice() {
            return;
        }
        // No row before the new one, and none after it, as far as was known
        let whole = self.stretches.remove(at);
        if whole.from.as_slice() < key {
            self.insert(Stretch {
                from: whole.from,
                to: key.to_vec(),
                ..Default::default()
            });
        }
        let next = key_after(key);
        if whole.to_end || next < whole.to {
            self.insert(Stretch {
                from: next,
                to: whole.to,
                to_end: whole.to_end,
                ..Default::default()
            });
        }
    }

    /// For the searches. A forward search from `key`: `(true, _)` if it is to
    /// start from another key, which `key` then is, or, with `(true, true)`,
    /// if there is no row at or after it at all.
    ///
    /// The key it is to start from is the end of a stretch, which is not
    /// part of the stretch and need not be a row: the search starts AT it.
    /// It may be at or past the upper bound of the search, which then has
    /// nothing to find (the caller's test).
    pub fn forward(&mut self, key: &mut Vec<u8>) -> (bool, bool) {
        let mut moved = false;
        loop {
            let at = self.at_or_before(key);
            if at == 0 {
                break;
            }
            let at = at - 1;
            if !self.stretches[at].to_end && *key >= self.stretches[at].to {
                break;
            }
            self.stretches[at].used = self.tick();
            moved = true;
            if self.stretches[at].to_end {
                return (true, true);
            }
            // and on, if another stretch begins there
            key.clone_from(&self.stretches[at].to);
        }
        (moved, false)
    }
    /// A forward search of `[asked, upper)` (an empty `upper`: to the end of
    /// the tree) found `found` (`None`: nothing). No row from `asked` up to
    /// the row found; or, with nothing found, up to `upper` and no further.
    pub fn forward_found(&mut self, asked: &[u8], upper: &[u8], found: Option<&[u8]>) {
        let mut made = Stretch {
            from: asked.to_vec(),
            ..Default::default()
        };
        // The stretch the search was asked from inside of is the start of
        // this one
        let at = self.at_or_before(asked);
        if at != 0 {
            let at = at - 1;
            let within = &self.stretches[at];
            if within.to_end || asked < within.to.as_slice() {
                // It says as much already: it ends at the row found, or
                // reaches the bound nothing was found below
                let said = match found {
                    Some(found) => !within.to_end && found == within.to.as_slice(),
                    None => within.to_end || (!upper.is_empty() && within.to.as_slice() >= upper),
                };
                if said {
                    self.stretches[at].used = self.tick(); // as it was
                    return;
                }
                made.from.clone_from(&within.from);
            }
        }
        match found {
            Some(found) => made.to = found.to_vec(),
            None if upper.is_empty() => made.to_end = true,
            None => made.to = upper.to_vec(),
        }
        if !made.to_end && made.to <= made.from {
            return; // found where it was asked for
        }
        self.insert(made);
    }
    /// A search for the last row before `bound` (`bounded` false: the last
    /// row of all): true if it is to go on below another bound, which
    /// `bound` then is (and `bounded` true).
    ///
    /// The stretch a bound is in or at the end of: it begins below the bound
    /// and reaches it. With no bound, the stretch that has no end.
    ///
    /// The bound it is to go on below is the start of a stretch, which is
    /// part of the stretch: the search is for keys before it. It may be at
    /// or before the lower bound of the search (or the empty key), which
    /// then has nothing to find (the caller's test).
    pub fn backward(&mut self, bound: &mut Vec<u8>, bounded: &mut bool) -> bool {
        let mut moved = false;
        loop {
            let at = if !*bounded {
                match self.stretches.last() {
                    Some(last) if last.to_end => self.stretches.len() - 1,
                    _ => break,
                }
            } else {
                let at = self.before(bound);
                if at == 0 {
                    break;
                }
                let at = at - 1;
                if !self.stretches[at].to_end && self.stretches[at].to < *bound {
                    break;
                }
                at
            };
            self.stretches[at].used = self.tick();
            moved = true;
            // and on, if another stretch ends there
            bound.clone_from(&self.stretches[at].from);
            *bounded = true;
        }
        moved
    }
    /// A search from the top of `[lower, asked)` (`asked` `None`: to the end
    /// of the tree) found `found` (`None`: nothing). No row after the row
    /// found up to `asked`; or, with nothing found, from `lower` on and no
    /// further down.
    pub fn backward_found(&mut self, asked: Option<&[u8]>, lower: &[u8], found: Option<&[u8]>) {
        let mut made = Stretch {
            from: found.map(key_after).unwrap_or_else(|| lower.to_vec()),
            ..Default::default()
        };
        // The stretch the bound asked for is in is the end of this one
        let at = match asked {
            None => match self.stretches.last() {
                Some(last) if last.to_end => Some(self.stretches.len() - 1),
                _ => None,
            },
            Some(asked) => {
                let at = self.before(asked);
                (at != 0
                    && (self.stretches[at - 1].to_end
                        || self.stretches[at - 1].to.as_slice() >= asked))
                    .then(|| at - 1)
            }
        };
        match (at, asked) {
            (Some(at), _) => {
                // It says as much already: it begins after the row found,
                // or at or before the bound nothing was found above
                if self.stretches[at].from <= made.from {
                    self.stretches[at].used = self.tick(); // as it was
                    return;
                }
                made.to.clone_from(&self.stretches[at].to);
                made.to_end = self.stretches[at].to_end;
            }
            (None, Some(asked)) => made.to = asked.to_vec(),
            (None, None) => made.to_end = true,
        }
        if !made.to_end && made.to <= made.from {
            return; // found right below the bound, or a range of no keys
        }
        self.insert(made);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a forward search from `key` is to start: the key itself when no
    /// stretch moves it, and `None` when there is nothing at or after it.
    fn start(walked: &mut Walked, key: &[u8]) -> Option<Vec<u8>> {
        let mut from = key.to_vec();
        let (_, nothing) = walked.forward(&mut from);
        (!nothing).then_some(from)
    }
    /// The bound a search for the last key before `bound` is to go on below.
    fn below(walked: &mut Walked, bound: &[u8]) -> Vec<u8> {
        let (mut bound, mut bounded) = (bound.to_vec(), true);
        walked.backward(&mut bound, &mut bounded);
        assert!(bounded);
        bound
    }
    fn key(k: &[u8]) -> Option<Vec<u8>> {
        Some(k.to_vec())
    }

    #[test]
    fn a_search_that_found_nothing_leaves_its_range_and_no_more() {
        // from the bottom
        let mut w = Walked::default();
        w.forward_found(b"b", b"d", None);
        assert_eq!(w.size(), 1);
        // The end of the stretch is the bound, which may be a row: a search
        // goes on AT it, and one that starts there starts there
        assert_eq!(start(&mut w, b"b"), key(b"d"));
        assert_eq!(start(&mut w, b"c"), key(b"d"));
        assert_eq!(start(&mut w, b"d"), key(b"d"));
        assert_eq!(start(&mut w, b"a"), key(b"a"));
        // and the start is part of it: a search from the top goes on below it
        assert_eq!(below(&mut w, b"d"), b"b");
        assert_eq!(below(&mut w, b"c"), b"b");
        assert_eq!(below(&mut w, b"b"), b"b");
        assert_eq!(below(&mut w, b"e"), b"e");
        // With no upper bound: nothing to the end of the tree
        w.forward_found(b"x", b"", None);
        assert_eq!(start(&mut w, b"y"), None);
        assert_eq!(start(&mut w, b"b"), key(b"d"));

        // from the top
        let mut w = Walked::default();
        w.backward_found(Some(b"d"), b"b", None);
        assert_eq!(w.size(), 1);
        assert_eq!(start(&mut w, b"b"), key(b"d"));
        assert_eq!(start(&mut w, b"a"), key(b"a"));
        assert_eq!(below(&mut w, b"d"), b"b");
        assert_eq!(below(&mut w, b"e"), b"e");
        // With no upper bound: from the lower bound on, not from the start
        w.backward_found(None, b"x", None);
        assert_eq!(start(&mut w, b"x"), None);
        assert_eq!(start(&mut w, b"e"), key(b"e"));
        // A range of no keys leaves nothing
        let mut w = Walked::default();
        w.forward_found(b"d", b"d", None);
        w.backward_found(Some(b"b"), b"d", None);
        assert!(w.empty());
    }

    #[test]
    fn a_search_that_found_a_row_leaves_what_lies_between_it_and_where_it_began() {
        let mut w = Walked::default();
        w.forward_found(b"b", b"x", Some(b"d"));
        assert_eq!(start(&mut w, b"b"), key(b"d"));
        assert_eq!(start(&mut w, b"d"), key(b"d"));
        let mut w = Walked::default();
        w.backward_found(Some(b"x"), b"b", Some(b"d"));
        // from the key after the row up to the bound
        assert_eq!(start(&mut w, b"d"), key(b"d"));
        assert_eq!(start(&mut w, b"d\0"), key(b"x"));
        assert_eq!(below(&mut w, b"x"), b"d\0");
    }

    #[test]
    fn a_stretch_that_says_as_much_already_stays_as_it_is() {
        let mut w = Walked::default();
        w.forward_found(b"b", b"", Some(b"x"));
        let made = w.now();
        // nothing found in ranges inside it, from either end
        w.forward_found(b"c", b"e", None);
        w.forward_found(b"c", b"x", None);
        w.backward_found(Some(b"e"), b"c", None);
        w.backward_found(Some(b"x"), b"b", None);
        assert_eq!(w.size(), 1);
        assert_eq!(start(&mut w, b"b"), key(b"x"));
        assert_eq!(below(&mut w, b"x"), b"b");
        // (not changed: a roll back to a point after it was made keeps it)
        w.rollback(made);
        assert_eq!(w.size(), 1);
    }

    #[test]
    fn stretches_that_overlap_become_one_and_those_that_touch_stay_apart() {
        // One that begins inside the new one and reaches past its end
        let mut w = Walked::default();
        w.forward_found(b"c", b"", Some(b"x"));
        w.forward_found(b"a", b"d", None);
        assert_eq!(w.size(), 1);
        assert_eq!(start(&mut w, b"a"), key(b"x"));
        // or has no end
        let mut w = Walked::default();
        w.forward_found(b"c", b"", None);
        w.forward_found(b"a", b"d", None);
        assert_eq!(w.size(), 1);
        assert_eq!(start(&mut w, b"a"), None);
        // One that begins before the new one and reaches into it
        let mut w = Walked::default();
        w.forward_found(b"b", b"d", None);
        w.backward_found(Some(b"f"), b"c", None);
        assert_eq!(w.size(), 1);
        assert_eq!(start(&mut w, b"b"), key(b"f"));
        assert_eq!(below(&mut w, b"f"), b"b");
        // and past its end
        let mut w = Walked::default();
        w.forward_found(b"b", b"", Some(b"x"));
        w.backward_found(Some(b"f"), b"a", None);
        assert_eq!(w.size(), 1);
        assert_eq!(start(&mut w, b"a"), key(b"x"));
        // Every one in between
        let mut w = Walked::default();
        w.forward_found(b"b", b"c", None);
        w.forward_found(b"d", b"e", None);
        w.forward_found(b"f", b"h", None);
        assert_eq!(w.size(), 3);
        w.backward_found(Some(b"g"), b"a", None);
        assert_eq!(w.size(), 1);
        assert_eq!(start(&mut w, b"a"), key(b"h"));
        // Those that touch stay two, and a search goes from one to the next
        let mut w = Walked::default();
        w.forward_found(b"b", b"d", None);
        w.forward_found(b"d", b"f", None);
        w.backward_found(Some(b"b"), b"a", None);
        assert_eq!(w.size(), 3);
        assert_eq!(start(&mut w, b"a"), key(b"f"));
        assert_eq!(below(&mut w, b"f"), b"a");
        // until a search that went through them leaves its own
        w.forward_found(b"a", b"f", None);
        assert_eq!(w.size(), 1);
    }

    #[test]
    fn a_put_splits_a_stretch_that_ends_at_a_bound_as_any_other() {
        let mut w = Walked::default();
        w.forward_found(b"b", b"d", None);
        // at the bound: not in the stretch
        w.put(b"d");
        assert_eq!(w.size(), 1);
        assert_eq!(start(&mut w, b"b"), key(b"d"));
        w.put(b"c");
        assert_eq!(w.size(), 2);
        assert_eq!(start(&mut w, b"b"), key(b"c"));
        assert_eq!(start(&mut w, b"c"), key(b"c"));
        assert_eq!(start(&mut w, b"c\0"), key(b"d"));
        assert_eq!(below(&mut w, b"d"), b"c\0");
        assert_eq!(below(&mut w, b"c"), b"b");
        // at its start: what is left begins after the key
        w.put(b"b");
        assert_eq!(w.size(), 2);
        assert_eq!(start(&mut w, b"b"), key(b"b"));
        assert_eq!(start(&mut w, b"b\0"), key(b"c"));
    }

    #[test]
    fn no_end_longer_than_a_tree_takes_is_kept() {
        let long = vec![b'k'; Walked::LONGEST + 1];
        let mut w = Walked::default();
        // a bound is an end as any other
        w.forward_found(b"b", &long, None);
        w.backward_found(Some(&long), b"b", None);
        w.backward_found(Some(b"x"), &long, None);
        assert!(w.empty());
        w.forward_found(b"b", &long[..Walked::LONGEST], None);
        assert_eq!(w.size(), 1);
        // and one that is not kept leaves those it would have taken in
        w.forward_found(b"a", &long, None);
        assert_eq!(w.size(), 1);
        assert_eq!(start(&mut w, b"b"), key(&long[..Walked::LONGEST]));
    }
}
