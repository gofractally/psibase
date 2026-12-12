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
    /// A search is remembered once the merged cursor has turned to the tree
    /// this often on its way (about three times for a removed row of the
    /// tree, once for a removal of a row that was never in it), and always
    /// when it started from a stretch. (Lowered by tests.)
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
        // Whatever begins inside the new stretch is part of it now. (It
        // cannot reach past the new one's end. That end is a row; or the end
        // of the stretch the new one was made from; or the bound a search
        // from the top was asked for when no stretch reached that bound, and
        // one that begins below a bound and reaches past it is one that
        // reaches it.)
        let first = self.before(&made.from);
        let mut last = first;
        while last < self.stretches.len() && (made.to_end || self.stretches[last].from < made.to) {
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
            self.insert(Stretch { from: whole.from, to: key.to_vec(), ..Default::default() });
        }
        let next = key_after(key);
        if whole.to_end || next < whole.to {
            self.insert(Stretch { from: next, to: whole.to, to_end: whole.to_end, ..Default::default() });
        }
    }

    /// For the searches. A forward search from `key`: `(true, _)` if it is to
    /// start from another key, which `key` then is, or, with `(true, true)`,
    /// if there is no row at or after it at all.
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
    /// It found `found` (`None`: nothing) having been asked for `asked`.
    pub fn forward_found(&mut self, asked: &[u8], found: Option<&[u8]>) {
        let mut made = Stretch { from: asked.to_vec(), ..Default::default() };
        // The stretch the search was asked from inside of is the start of
        // this one
        let at = self.at_or_before(asked);
        if at != 0 {
            let at = at - 1;
            if self.stretches[at].to_end || asked < self.stretches[at].to.as_slice() {
                if !self.stretches[at].to_end && found == Some(self.stretches[at].to.as_slice()) {
                    self.stretches[at].used = self.tick(); // as it was
                    return;
                }
                made.from.clone_from(&self.stretches[at].from);
            }
        }
        match found {
            Some(found) => made.to = found.to_vec(),
            None => made.to_end = true,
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
    /// It found `found` (`None`: nothing) having been asked for `asked`
    /// (`None`: the last row of all).
    pub fn backward_found(&mut self, asked: Option<&[u8]>, found: Option<&[u8]>) {
        let mut made = Stretch { from: found.map(key_after).unwrap_or_default(), ..Default::default() };
        // The stretch the bound asked for is in is the end of this one
        let at = match asked {
            None => match self.stretches.last() {
                Some(last) if last.to_end => Some(self.stretches.len() - 1),
                _ => None,
            },
            Some(asked) => {
                let at = self.before(asked);
                (at != 0
                    && (self.stretches[at - 1].to_end || self.stretches[at - 1].to.as_slice() >= asked))
                    .then(|| at - 1)
            }
        };
        match (at, asked) {
            (Some(at), _) => {
                if self.stretches[at].from == made.from {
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
            return; // found right below the bound
        }
        self.insert(made);
    }
}
