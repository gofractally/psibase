//! The block something was read at, and what that says about which of two
//! things is newer.
//!
//! Every answer from the node says the block it was read at: a
//! subscription's answer and its events by their number (the socket's
//! one ordered channel), an answer over HTTP by the node's reply headers
//! `Psibase-Block` (the number) and `Psibase-Block-Id` (its id), and an
//! applied transaction by the block it is in, which the reply to its push
//! names in its body (number and id). State a plugin
//! keeps of the chain is tagged with the block it is as of, and:
//!
//! - what is of a HIGHER block replaces what is held;
//! - what is of a LOWER block is dropped: an answer that was on its way
//!   while something newer arrived never overwrites it;
//! - what is of the SAME number under ANOTHER id is a reset: the chain
//!   went another way (a fork), and what is held is read again;
//! - what says no block at all (a node without the headers) is older than
//!   anything tagged, and stands only where nothing tagged is held.
//!
//! A plugin never reads again to learn of its own write: when its
//! transaction is applied it changes what it holds from what it wrote,
//! tagged with the block the transaction was applied in, and a later read
//! may only move it forward.

use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// A block: its number and its id (64 lower-case hex digits; empty where
/// only the number is known, as for a subscription's updates).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Stamp {
    pub number: u32,
    pub id: String,
}

/// An answer's bytes with the block they were read at, if the node said.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Stamped {
    pub body: Vec<u8>,
    pub block: Option<Stamp>,
}

/// What something read at one block is to what is held as of another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// It replaces what is held.
    Newer,
    /// It is dropped: what is held is newer.
    Older,
    /// The same number under another id: what is held is of another fork.
    /// It replaces what is held, and whatever else is held of that block
    /// is to be read again.
    Reset,
}

/// What to do with something read at `got` when what is held is as of `held`.
pub fn order(held: Option<&Stamp>, got: Option<&Stamp>) -> Order {
    match (held, got) {
        (None, _) => Order::Newer,
        (Some(_), None) => Order::Older,
        (Some(held), Some(got)) if got.number > held.number => Order::Newer,
        (Some(held), Some(got)) if got.number < held.number => Order::Older,
        // The same number: the same block, unless both name an id and they differ.
        (Some(held), Some(got))
            if !held.id.is_empty() && !got.id.is_empty() && held.id != got.id =>
        {
            Order::Reset
        }
        (Some(_), Some(_)) => Order::Newer,
    }
}

/// Applies the rule to a tag that is held: moves it to `got` unless `got`
/// is older, and says which it was. The caller replaces what the tag is
/// of exactly when the answer is not [`Order::Older`].
pub fn apply_if_newer(held: &mut Option<Stamp>, got: Option<&Stamp>) -> Order {
    let order = order(held.as_ref(), got);
    if order != Order::Older {
        if let Some(got) = got {
            *held = Some(got.clone());
        }
    }
    order
}

// ------------------------------------------------------------- the floor
//
// A query says the block it wants to be answered at or after
// (gofractally/psibase#2425): the request header [`AT_LEAST_BLOCK`]. A node
// that knows it waits for that block, for a bounded time, and answers with
// what it then has; a node that does not answers at once. Either way the
// answer says its real block, and what an answer BELOW the block asked for
// is, is the client's to judge, by the one rule below. Every host applies
// it (the browser's is `packages/user/Supervisor/ui/src/host/floor.ts`,
// which states the same numbers); a plugin does not: it asks its host
// ([`crate::host::read`], [`crate::host::read_at`]) and is given the answer
// the rule let through, with its stamp.
//
// THE FLOOR is the block a host sends: the highest block what it shows has
// been seen at. It rises with the block of every event delivered, the
// block the user's own transaction is in, and the stamp of every answer
// used; it belongs to one view of the chain (a page view, a session of the
// terminal) and starts at none. The header is a request to wait and never
// a condition: nothing may be left unable to load for it.

/// The request header: the block the answer should be of, or later, in
/// decimal. The node's contract: do not rename.
pub const AT_LEAST_BLOCK: &str = "Psibase-At-Least-Block";
/// The reply header of an answer the node parked: for how many milliseconds.
pub const WAITED: &str = "Psibase-Waited";

/// How far below the floor an answer may be and still be "the node is a
/// moment behind": the 3 blocks beyond which the node does not wait.
pub const NEAR_BLOCKS: u32 = 3;
/// After an answer the node did NOT wait for (it does not know the header,
/// there is no session, its list is full): how often it is asked again.
pub const ASK_AGAIN_TIMES: u32 = 3;
/// And how long apart: in all about one block interval.
pub const ASK_AGAIN_MS: u32 = 350;
/// After an answer the node parked until its own wait ran out: how often
/// it is asked again, at once (the node's wait is the pause).
pub const ASK_AGAIN_AFTER_WAIT: u32 = 1;

/// What an answer is to the floor it was asked for with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Floor {
    /// At the floor or above, or the node said no block, or there is no
    /// floor: the answer is used (and the floor rises to its stamp).
    Use,
    /// 1 to [`NEAR_BLOCKS`] below: what is held is kept and the node is
    /// asked again, a bounded number of times ([`ask_again`]); then the
    /// answer is used as it is and the floor comes DOWN to it.
    Again,
    /// Further below: the chain that was known is gone, or another node
    /// answered. The floor is dropped, the answer is used, and what is
    /// held of the chain is read again.
    Far,
}

/// The rule: what an answer stamped `got` is to a floor of `floor` (0: none).
pub fn against_floor(floor: u32, got: Option<&Stamp>) -> Floor {
    match got {
        Some(got) if floor != 0 && got.number != 0 && got.number < floor => {
            match floor - got.number <= NEAR_BLOCKS {
                true => Floor::Again,
                false => Floor::Far,
            }
        }
        _ => Floor::Use,
    }
}

/// Whether an answer that was short is asked for once more, and after how
/// many milliseconds: `asked` is how often it was asked again already,
/// `waited` whether the node parked the last one ([`WAITED`]). `None`: no
/// more; the answer is used as it is.
pub fn ask_again(asked: u32, waited: bool) -> Option<u32> {
    match waited {
        true => (asked < ASK_AGAIN_AFTER_WAIT).then_some(0),
        false => (asked < ASK_AGAIN_TIMES).then_some(ASK_AGAIN_MS),
    }
}

/// What a plugin's own `at_least` ([`crate::host::read_at`]) adds to the
/// floor a host holds: nothing when it is more than [`NEAR_BLOCKS`] above
/// what the node answers (that is not the host's knowledge of the chain:
/// it is not asked for again and drops nothing); otherwise the higher.
pub fn wanted(held: u32, explicit: u32, got: Option<&Stamp>) -> u32 {
    match got {
        Some(got)
            if explicit > held
                && got.number != 0
                && explicit - got.number.min(explicit) > NEAR_BLOCKS =>
        {
            held
        }
        _ => held.max(explicit),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_below_the_floor_is_asked_again_when_near_and_drops_the_floor_when_far() {
        let got = |number| Some(at(number, "aa"));
        // At or above the floor; no stamp; no floor: used.
        assert_eq!(against_floor(50, got(50).as_ref()), Floor::Use);
        assert_eq!(against_floor(50, got(51).as_ref()), Floor::Use);
        assert_eq!(against_floor(50, None), Floor::Use);
        assert_eq!(against_floor(0, got(7).as_ref()), Floor::Use);
        // The event of block 50 came while the head was 49: asked again.
        assert_eq!(against_floor(50, got(49).as_ref()), Floor::Again);
        assert_eq!(against_floor(50, got(47).as_ref()), Floor::Again);
        // More than 3 short: the chain that was known is gone.
        assert_eq!(against_floor(50, got(46).as_ref()), Floor::Far);
        assert_eq!(against_floor(50, got(1).as_ref()), Floor::Far);
    }

    #[test]
    fn asking_again_is_bounded_whether_or_not_the_node_waited() {
        // A node that does not know the header: 3 more asks, 350 ms apart.
        assert_eq!(
            (0..5)
                .map(|asked| ask_again(asked, false))
                .collect::<Vec<_>>(),
            [Some(350), Some(350), Some(350), None, None]
        );
        // A node that parked the request and whose wait ran out: 1 more, at once.
        assert_eq!(
            (0..3)
                .map(|asked| ask_again(asked, true))
                .collect::<Vec<_>>(),
            [Some(0), None, None]
        );
    }

    #[test]
    fn a_plugins_own_block_counts_only_while_the_node_can_be_waited_for_it() {
        let got = |number| Some(at(number, ""));
        assert_eq!(wanted(40, 50, got(49).as_ref()), 50);
        assert_eq!(wanted(40, 50, got(47).as_ref()), 50);
        assert_eq!(wanted(40, 50, got(46).as_ref()), 40);
        assert_eq!(wanted(0, 9000, got(46).as_ref()), 0);
        assert_eq!(wanted(60, 50, got(46).as_ref()), 60);
        // No stamp: nothing says the answer is short.
        assert_eq!(wanted(40, 50, None), 50);
        // The two rules together: a read for an event of block 50, answered at 49 and then at 50.
        let floor = wanted(0, 50, got(49).as_ref());
        assert_eq!(against_floor(floor, got(49).as_ref()), Floor::Again);
        assert_eq!(against_floor(floor, got(50).as_ref()), Floor::Use);
    }

    fn at(number: u32, id: &str) -> Stamp {
        Stamp {
            number,
            id: id.to_string(),
        }
    }

    #[test]
    fn an_older_answer_never_overwrites_a_newer_row() {
        let mut held = None;
        // Nothing held: anything stands, also what says no block.
        assert_eq!(apply_if_newer(&mut held, None), Order::Newer);
        assert_eq!(apply_if_newer(&mut held, Some(&at(10, "aa"))), Order::Newer);
        // The plugin's own write, applied in block 12.
        assert_eq!(apply_if_newer(&mut held, Some(&at(12, "cc"))), Order::Newer);
        // A read that was answered at block 11 arrives after it: dropped.
        assert_eq!(apply_if_newer(&mut held, Some(&at(11, "bb"))), Order::Older);
        assert_eq!(held, Some(at(12, "cc")));
        // One that says no block is older than anything tagged.
        assert_eq!(apply_if_newer(&mut held, None), Order::Older);
        // The same block again is the same state; a later one moves it on.
        assert_eq!(apply_if_newer(&mut held, Some(&at(12, "cc"))), Order::Newer);
        assert_eq!(apply_if_newer(&mut held, Some(&at(13, "dd"))), Order::Newer);
        assert_eq!(held, Some(at(13, "dd")));
    }

    #[test]
    fn a_row_the_client_wrote_is_as_of_the_block_its_push_was_answered_with() {
        // Written by an own transaction the node answered at the level
        // `block`: block 12, published, with its id.
        let mut held = Some(at(12, "cc"));
        // A read that was on its way, answered at block 11: dropped.
        assert_eq!(apply_if_newer(&mut held, Some(&at(11, "bb"))), Order::Older);
        // One that says no block at all is older too.
        assert_eq!(apply_if_newer(&mut held, None), Order::Older);
        assert_eq!(held, Some(at(12, "cc")));
        // A read at block 12 or above stands, whatever it says of the write.
        assert_eq!(apply_if_newer(&mut held, Some(&at(12, "cc"))), Order::Newer);
        assert_eq!(apply_if_newer(&mut held, Some(&at(15, "ee"))), Order::Newer);
        // Block 12 under another id: the block of the write was undone.
        let mut held = Some(at(12, "cc"));
        assert_eq!(apply_if_newer(&mut held, Some(&at(12, "dd"))), Order::Reset);
        assert_eq!(held, Some(at(12, "dd")));
    }

    #[test]
    fn the_same_number_under_another_id_is_a_reset_and_an_event_is_newer_than_a_read_below_it() {
        let mut held = Some(at(20, "aa"));
        assert_eq!(apply_if_newer(&mut held, Some(&at(20, "ff"))), Order::Reset);
        assert_eq!(held, Some(at(20, "ff")));
        // An event of block 21 (the socket gives numbers, no id) is newer
        // than a query answered at block 20, whichever arrives first.
        let mut row = Some(at(21, ""));
        assert_eq!(apply_if_newer(&mut row, Some(&at(20, "ff"))), Order::Older);
        let mut row = Some(at(20, "ff"));
        assert_eq!(apply_if_newer(&mut row, Some(&at(21, ""))), Order::Newer);
        // Where one side has no id, the same number is the same block.
        assert_eq!(order(Some(&at(21, "")), Some(&at(21, "ab"))), Order::Newer);
    }
}
