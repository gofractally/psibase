//! Who controls which token, as this service keeps it.
//!
//! A token is controlled by whoever holds its NFT, and that is the `nft`
//! service's state. What an account controls is kept here too, as a list
//! of its own: the tokens it controls and the tokens whose control has
//! been offered to it and waits to be taken. `nft` tells this service, the
//! NFTs' issuer, of every movement somebody else makes (`Action::NftMoved`);
//! the one movement this service makes itself, sending a new token's NFT
//! to its creator, it records as it makes it. So listing an account's
//! tokens is a read of that account's own records: nothing is searched
//! and `nft` is not asked.
//!
//! The list is in the order of the tokens' numbers, cut into records of at
//! most [`MAX_OWNED`] entries. A record's key is the account and the
//! lowest number the record may hold; the first record's is 0. An entry
//! goes into the record with the greatest such number not above its
//! token's; a record that would pass the limit is cut in two halves, the
//! upper becoming a record of its own. For most accounts there is one
//! record. A change touches at most two.
//!
//! An entry is one number ([`Entry`]), and a record's entries are held
//! here exactly as they are stored: a record is read into one buffer,
//! changed in it and written from it, with nothing copied in between.
//! (This service is to fit in one page of memory; see the README.)

use crate::events::{Audience, Event};
use crate::ledger::Ledger;
use crate::{Account, Tid};

/// The most entries one record holds.
pub const MAX_OWNED: usize = 128;

/// A token in an account's list, as it is stored: twice the token's
/// number, plus one if its control was only offered to the account and
/// not taken yet. So the entries of a list are in the order of their
/// tokens' numbers when they are in their own.
pub type Entry = u32;

/// The highest number a token can have: an entry holds a token's number
/// in 31 bits.
pub const MAX_TOKEN: Tid = Tid::MAX >> 1;

pub const fn entry(token: Tid, offered: bool) -> Entry {
    token << 1 | offered as u32
}
pub const fn token_of(entry: Entry) -> Tid {
    entry >> 1
}
pub const fn is_offered(entry: Entry) -> bool {
    entry & 1 == 1
}

/// What a token is in an account's list, as `Event::OwnedSet` says it to
/// the account each time it changes.
pub mod held {
    /// Not in the list (any more): it no longer controls the token, or
    /// the offer of it was taken back.
    pub const NOT: u8 = 0;
    /// Control of it is offered to the account, which has not taken it.
    pub const OFFERED: u8 = 1;
    /// The account controls it.
    pub const CONTROLLED: u8 = 2;
}

/// Says to `account` what `token` now is in its list.
fn tell<L: Ledger>(l: &mut L, account: Account, token: Tid, held: u8) {
    l.emit(Audience::of(&[account]), Event::OwnedSet { account, token, held });
}

/// What `nft` tells an issuer of, one bit each: the same numbers as the
/// mask the issuer sets there (`nft::notify`).
pub mod moved {
    /// Offered by its holder (`from`) to `to`, who has not taken it.
    pub const OFFERED: u8 = 1 << 0;
    /// The offer to `to` was taken back by the holder (`from`).
    pub const TAKEN_BACK: u8 = 1 << 1;
    /// `to` took it: it was `from`'s and is `to`'s.
    pub const TAKEN: u8 = 1 << 2;
    /// Its holder (`from`) destroyed it.
    pub const BURNED: u8 = 1 << 3;
    pub const ALL: u8 = OFFERED | TAKEN_BACK | TAKEN | BURNED;
}

/// Puts `token` in `account`'s list, as controlled or as offered. One
/// already there is replaced, except that a token the account controls is
/// not made an offer.
pub fn put<L: Ledger>(l: &mut L, account: Account, token: Tid, offered: bool) {
    put_within(l, account, token, offered, MAX_OWNED)
}

/// [`put`] with records of at most `limit` entries, for tests.
pub fn put_within<L: Ledger>(l: &mut L, account: Account, token: Tid, offered: bool, limit: usize) {
    let (start, mut entries) = l.owned_at(account, token).unwrap_or((0, Vec::new()));
    match entries.binary_search_by_key(&token, |e| token_of(*e)) {
        Ok(at) => {
            if is_offered(entries[at]) == offered || !is_offered(entries[at]) {
                return;
            }
            entries[at] = entry(token, offered);
        }
        Err(at) => entries.insert(at, entry(token, offered)),
    }
    if entries.len() > limit.max(1) {
        // Two halves; the upper is a record of its own from its first
        // token up. Everything stays in order, and nothing else moves.
        let upper = entries.split_off(entries.len() / 2);
        l.set_owned(account, token_of(upper[0]), Some(upper));
    }
    l.set_owned(account, start, Some(entries));
    tell(l, account, token, if offered { held::OFFERED } else { held::CONTROLLED });
}

/// Takes `token` out of `account`'s list. With `only_offered`, only if it
/// is there as an offer. One that is not there is nothing to do.
pub fn remove<L: Ledger>(l: &mut L, account: Account, token: Tid, only_offered: bool) {
    let Some((start, mut entries)) = l.owned_at(account, token) else {
        return;
    };
    let Ok(at) = entries.binary_search_by_key(&token, |e| token_of(*e)) else {
        return;
    };
    if only_offered && !is_offered(entries[at]) {
        return;
    }
    entries.remove(at);
    // An empty record is not kept: an account with no record has no tokens.
    l.set_owned(account, start, (!entries.is_empty()).then_some(entries));
    tell(l, account, token, held::NOT);
}
