//! What `union-vote` tells people.
//!
//! That the members of a union, or the votes they hold, changed
//! (`MEMBERS_CHANGED`). It goes to the members before and after and to
//! the union's account, and to nobody else; it carries the account. A
//! session acting as the union follows it and asks again who it may act as.
//!
//! What happens to a union's motions: one was opened (`MOTION_OPENED`), a
//! member voted (`VOTED`), one ended (`MOTION_ENDED`). Each goes to the
//! union's members AS THEY ARE WHEN IT IS EMITTED and to the union's
//! account, and to nobody else. None carries a motion's actions: what a
//! motion would send is read, once, where somebody looks at it.
//!
//! A MOTION WHOSE VOTING PERIOD ENDS WITH NOBODY SENDING ANYTHING is told
//! by no event: nothing happens on the chain then.
//!
//! Streamed as a UI event: the node keeps nothing of it. The same kind
//! and the same number as `auth-multi`'s `MembersChanged` (its event 6),
//! so the two services' member changes read alike.

use event_wire::{Account, Audience, Kind};
use psibase::AccountNumber;
use psio::pssz::{BoundedList, BoundedString};

/// Which of the service's events says that a union's members changed.
/// Part of the interface.
pub const MEMBERS_CHANGED: u8 = 6;

/// The data of `MEMBERS_CHANGED`: the union whose members, or their
/// votes, changed.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
pub struct MembersChanged {
    pub account: AccountNumber,
}

/// The account of a `MEMBERS_CHANGED` event's data. None: another event,
/// or not its data.
pub fn members_changed(index: u8, data: &[u8]) -> Option<AccountNumber> {
    if index != MEMBERS_CHANGED {
        return None;
    }
    psio::from_pssz::<MembersChanged>(data)
        .ok()
        .map(|event| event.account)
}

/// Which of the service's events says that a motion was opened, that a
/// member voted, and that a motion ended. Part of the interface.
pub const MOTION_OPENED: u8 = 7;
pub const VOTED: u8 = 8;
pub const MOTION_ENDED: u8 = 9;

/// The most ended motions one `MOTION_ENDED` names as no longer kept.
/// (One is erased for each motion that ends, once a union has
/// `MAX_PAST` of them.)
pub const MAX_FORGOTTEN: usize = 64;

/// The data of `MOTION_OPENED`: the motion as it is when it was opened.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
pub struct MotionOpened {
    pub id: u64,
    /// The union.
    pub account: AccountNumber,
    pub proposer: AccountNumber,
    pub title: BoundedString<{ crate::MAX_TITLE_BYTES }>,
    /// Block times, seconds.
    pub opened: u32,
    pub closes: u32,
    /// The proposer voted yes in the same action, with the `votes` it
    /// holds (0 where it did not vote).
    pub voted_yes: bool,
    pub votes: u32,
    /// The service's own count as it was opened: more than half of all
    /// votes said yes (the proposer's yes alone can be that).
    pub passed: bool,
}

/// The data of `VOTED`: one member's vote, and what the service counts
/// the motion as after it.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
pub struct Voted {
    pub id: u64,
    /// The union.
    pub account: AccountNumber,
    pub member: AccountNumber,
    pub yes: bool,
    /// The votes the member holds, as counted now.
    pub votes: u32,
    /// Block time, seconds.
    pub when: u32,
    /// The service's own count after this vote: more than half of all
    /// votes said yes; and it can no longer pass whoever else says yes.
    pub passed: bool,
    pub cannot_pass: bool,
}

/// The data of `MOTION_ENDED`: how a motion ended (`EXECUTED`, `EXPIRED`
/// or `WITHDRAWN`) and when, and the ended motions of its union that are
/// no longer kept from now on.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
pub struct MotionEnded {
    pub id: u64,
    /// The union.
    pub account: AccountNumber,
    pub state: u8,
    /// Block time, seconds.
    pub ended: u32,
    pub forgotten: BoundedList<u64, MAX_FORGOTTEN>,
}

/// Who is told of a motion: the union's account and its members as they
/// are now, each once.
pub fn motion_readers(account: Account, members: &[Account]) -> Vec<Account> {
    readers(account, members, &[])
}

/// Emits one of the motion events to `readers`. Inside a transaction only.
pub fn emit_motion<T: psio::pssz::PsszPack<psio::pssz::Pssz>>(
    index: u8,
    event: &T,
    readers: Vec<Account>,
) {
    emit(index, &psio::to_pssz(event), readers);
}

fn emit(index: u8, data: &[u8], readers: Vec<Account>) {
    let packed = event_wire::pack(&Audience::Accounts(readers), index, data);
    #[cfg(target_family = "wasm")]
    unsafe {
        psibase::native_raw::emitEvent(Kind::Ui as u32, packed.as_ptr(), packed.len() as u32)
    }
    #[cfg(not(target_family = "wasm"))]
    let _ = (packed, Kind::Ui);
}

/// Who is told: the account first, then the members after, then the
/// members before, each once, at most `event_wire::MAX_READERS` (the
/// last of the former members are the ones cut).
pub fn readers(account: Account, after: &[Account], before: &[Account]) -> Vec<Account> {
    let mut all = vec![account];
    all.extend(after);
    all.extend(before);
    let mut list = match Audience::of(&all) {
        Audience::Accounts(list) => list,
        Audience::Public => Vec::new(),
    };
    list.truncate(event_wire::MAX_READERS);
    list
}

/// Emits that the members of `account` changed, to `readers`. Inside a
/// transaction only.
pub fn emit_members_changed(account: AccountNumber, readers: Vec<Account>) {
    emit(
        MEMBERS_CHANGED,
        &psio::to_pssz(&MembersChanged { account }),
        readers,
    );
}
