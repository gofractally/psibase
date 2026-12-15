//! What `union-vote` tells people: that the members of a union, or the
//! votes they hold, changed. It goes to the members before and after and
//! to the union's account, and to nobody else; it carries the account. A
//! session acting as the union follows it and asks again who it may act as.
//!
//! Streamed as a UI event: the node keeps nothing of it. The same kind
//! and the same number as `auth-multi`'s `MembersChanged` (its event 6),
//! so the two services' member changes read alike.

use event_wire::{Account, Audience, Kind};
use psibase::AccountNumber;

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
    let data = psio::to_pssz(&MembersChanged { account });
    let packed = event_wire::pack(&Audience::Accounts(readers), MEMBERS_CHANGED, &data);
    #[cfg(target_family = "wasm")]
    unsafe {
        psibase::native_raw::emitEvent(Kind::Ui as u32, packed.as_ptr(), packed.len() as u32)
    }
    #[cfg(not(target_family = "wasm"))]
    let _ = (packed, Kind::Ui);
}
