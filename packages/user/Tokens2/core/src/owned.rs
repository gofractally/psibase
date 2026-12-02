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

use crate::ledger::Ledger;
use crate::{Account, Tid};

/// The most entries one record holds.
pub const MAX_OWNED: usize = 128;

/// A token in an account's list: one it controls, or one whose control
/// was offered to it and that it has not taken yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owned {
    pub token: Tid,
    pub offered: bool,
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
    match entries.binary_search_by_key(&token, |entry| entry.token) {
        Ok(at) => {
            if entries[at].offered == offered || !entries[at].offered {
                return;
            }
            entries[at].offered = offered;
        }
        Err(at) => entries.insert(at, Owned { token, offered }),
    }
    if entries.len() > limit.max(1) {
        // Two halves; the upper is a record of its own from its first
        // token up. Everything stays in order, and nothing else moves.
        let upper = entries.split_off(entries.len() / 2);
        l.set_owned(account, upper[0].token, Some(&upper));
    }
    l.set_owned(account, start, Some(&entries));
}

/// Takes `token` out of `account`'s list. With `only_offered`, only if it
/// is there as an offer. One that is not there is nothing to do.
pub fn remove<L: Ledger>(l: &mut L, account: Account, token: Tid, only_offered: bool) {
    let Some((start, mut entries)) = l.owned_at(account, token) else {
        return;
    };
    let Ok(at) = entries.binary_search_by_key(&token, |entry| entry.token) else {
        return;
    };
    if only_offered && !entries[at].offered {
        return;
    }
    entries.remove(at);
    // An empty record is not kept: an account with no record has no tokens.
    l.set_owned(account, start, (!entries.is_empty()).then_some(&entries[..]));
}
