#![allow(non_snake_case)]

use crate::{AccountNumber, Claim};

pub const MIN_ALLOWED_ACCOUNT_LENGTH: u8 = 8;
// TODO: tables
#[derive(
    Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema, psio::JsonText, psio::Serde,
)]
pub struct Account {
    pub accountNum: AccountNumber,
    pub authService: AccountNumber,
    pub authSequence: u64,
    /// The sequence of the account's last sequenced transaction
    /// (gofractally/psibase#2512); 0 if none
    pub txSequence: u32,
    /// A name encoded as 24 padded base-38 digits. Of a primary account:
    /// the name it was registered with. Of a sub-account: its own name,
    /// the label its primary gave it (`setSubName`), and 0 while it has
    /// none. A sub-account's row does not hold its primary's name: that
    /// is in the primary's row.
    pub fullName: u128,
    /// Bit 0 ([`HELD`]): the account is held by administration. Bit 1
    /// ([`ACTS_AS_PRIMARY`]): the sub-account acts as its primary
    /// account. Bit 2 ([`OWNER_FROZEN`]): the account's owner froze it.
    /// The other bits are reserved and 0.
    pub state: u8,
}

/// The bit of [`Account::state`] that says the account is held by
/// administration (`freeze` sets it, `unfreeze` clears it). While it is
/// set nothing is sent as the account: `decider` answers `accounts`
/// for it, which says no to every question of authority. Code the
/// account runs is asked no such question: it runs when it is called,
/// and what it calls is called as the account. Reading stays
/// open: a held account still signs in, and its auth service, its
/// `authSequence` and the rows other services keep for it are as they
/// were.
pub const HELD: u8 = 1;

/// The bit of [`Account::state`] that says a sub-account acts as its
/// primary account: an action of a transaction that the sub-account
/// sends is run with the primary account as its sender (`transact`).
/// Only the primary sets it and clears it (`setActAs`). A hold and its
/// release leave it as it is, as naming the sub-account and the
/// sub-account's own `signOut` and `incAuthSeq` do; a new auth service
/// of the sub-account (`setAuthServ`) and a change of its own code
/// (`codeChanged`) clear it, in the write that moves `authSequence`, so
/// that the primary has to set it again for what the account then is.
///
/// IT DOES NOT OUTLIVE THE PRIMARY THAT GAVE IT: every move of the
/// PRIMARY account's own `authSequence` (its `setAuthServ`, `incAuthSeq`
/// by its auth service, a change of its code, its `signOut`) clears the
/// bit of every sub-account of that primary that has it, in the same
/// action, and moves each such sub-account's own `authSequence` by one,
/// as `setActAs` with `false` does (a sub-account's number at its end
/// is left, and the bit goes all the same). So nobody acts as the
/// primary by a word it gave before it took another auth service or
/// other code, before it signed out, or before a change of its keys or
/// a recovery FOR WHICH ITS AUTH SERVICE MOVES THE PRIMARY'S OWN NUMBER
/// (`auth-sig` and `auth-multi` do, for the keys and the members they
/// keep for the account itself).
///
/// IT STAYS WHERE THE KEYS THAT SPEAK FOR THE PRIMARY CHANGE AND THE
/// PRIMARY'S OWN NUMBER DOES NOT. `accounts` ends the bit, and it knows
/// an account's auth service and nothing of whose keys that service
/// goes by. So a sub-account that has the bit goes on acting as the
/// primary, by a word given under the keys before, after each of
/// these:
///
/// - the primary is under `auth-delg`, and its OWNER account gets new
///   keys or is recovered: the owner's number moves; the owned
///   account's moves only where it names another owner;
/// - the primary is a shared account (`auth-multi`), and a member of
///   it that is itself an account gets new keys or is recovered: the
///   member's number moves, the shared account's does not;
/// - the primary is a shared account whose members a definer answers
///   (`auth-multi`), and that answer changes: no number moves;
/// - the primary is under `auth-dyn`, and its manager, or what the
///   manager answers for it, changes: `auth-dyn` moves no number;
/// - the account that is the primary's auth service gets other code:
///   that account's number moves, not the primary's.
///
/// Whoever then speaks for such a primary takes the bits back itself:
/// every one by `signOut`, one by `setActAs` with `false`.
pub const ACTS_AS_PRIMARY: u8 = 2;

/// The bit of [`Account::state`] that says the account's owner froze it
/// (`ownerFreeze`). While it is set nothing is sent as the account, by
/// its auth service or through its owner's entry: `decider` answers
/// `accounts` for it, as for an account that is held, and `ownerAuth`
/// refuses it. A frozen account runs no code: one that runs code is not
/// frozen, and a change of the code of a frozen account is refused
/// (`codeChanged`), whoever sends it. Reading
/// stays open, as under [`HELD`]. No action clears the bit: not the
/// owner's, not the auth service's, and not `unfreeze`, which releases
/// the hold of administration and nothing else.
///
/// THE FREEZE REACHES THE ACCOUNT'S SUB-ACCOUNTS, every one, made before
/// the freeze or after it. The bit is in the primary account's row
/// alone, and each of `<account>+1` to `+255` is judged by it: nothing
/// is sent as one (`decider` answers `accounts` for it, which says no),
/// the code of one is not changed (`codeChanged`), and an account is not
/// frozen while one of them runs code (`ownerFreeze`). The hold of
/// administration ([`HELD`]) does not reach them: a sub-account of a
/// held account is as it was.
pub const OWNER_FROZEN: u8 = 4;

/// Who owns an account. One kind so far: a key. A later kind is one more
/// variant after the last, which leaves the packed form of a key as it
/// is. An account with no owner has none of these: `ownerOf` answers
/// `owner` absent.
///
/// The owner of an account acts as it without its auth service being
/// asked, through `transact::asOwner`. In JSON a key owner is
/// `{"Key":{"verifier":"<64 hex digits>","rawData":"<hex>"}}`.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
    async_graphql::Union,
)]
pub enum Owner {
    /// A key, as a transaction's claim carries it: the hash of the code
    /// that checks the key, all 32 bytes, and the key's bytes.
    Key(Claim),
}

/// What `ownerOf` answers: the account's owner, if it has one, and its
/// `ownerSequence`.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Ownership {
    pub owner: Option<Owner>,
    /// 0 for an account that never had an owner, 1 with its first owner,
    /// and one more at every change of owner.
    pub ownerSequence: u64,
}

/// `cause` of `ownerChanged`: the account was made with this owner
/// (`newOwned`).
pub const OWNER_CREATED: u8 = 0;
/// `cause` of `ownerChanged`: the account had no owner and took this one
/// (`claimOwner`).
pub const OWNER_CLAIMED: u8 = 1;

impl Account {
    /// What `fullName` holds, as text: a primary account's registered
    /// name; a sub-account's label, empty while it has none.
    pub fn own_name(&self) -> String {
        crate::unpack_account_name(self.fullName)
    }

    /// THE NAME THE ACCOUNT'S NUMBER IS WRITTEN AS: a primary account's
    /// registered name, and for a sub-account its primary's name and `+N`.
    /// Read back as an account it is this account's number, whatever label
    /// a sub-account has. `primary` is the row of the account's primary
    /// account; for a primary account that is the row itself. Any other
    /// row is refused (a panic, which ends a service's action with these
    /// words): the name of another account is never given in silence.
    pub fn numbered_name(&self, primary: &Account) -> String {
        assert!(
            primary.accountNum == self.accountNum.base(),
            "not the row of the account's primary account"
        );
        let mut name = crate::unpack_account_name(primary.fullName);
        if self.accountNum.is_subaccount() {
            name.push('+');
            name.push_str(&self.accountNum.subaccount().to_string());
        }
        name
    }

    /// HOW THE ACCOUNT IS SHOWN TO A PERSON: a sub-account that has a
    /// label as its primary's name, `/` and the label; every other account
    /// by [`Self::numbered_name`]. A label is the primary's to change, so
    /// this text is for reading only: it is no account's number, and
    /// nothing is authorised by it. `primary`: as there.
    pub fn display_name(&self, primary: &Account) -> String {
        // (the row is held to the account by this, with or without a label)
        let numbered = self.numbered_name(primary);
        if self.accountNum.is_subaccount() && self.fullName != 0 {
            let mut name = crate::unpack_account_name(primary.fullName);
            name.push('/');
            name.push_str(&self.own_name());
            name
        } else {
            numbered
        }
    }
}

/// [`Account::numbered_name`] of an account, asked of `accounts`: the
/// account's row, and its primary's where it is a sub-account. None where
/// one of them is not there. For a service; two calls at most.
pub fn numbered_name(account: AccountNumber) -> Option<String> {
    use crate::ServiceWrapper;
    let row = Wrapper::call().getAccount(account)?;
    if account.is_subaccount() {
        let primary = Wrapper::call().getAccount(account.base())?;
        Some(row.numbered_name(&primary))
    } else {
        Some(row.numbered_name(&row))
    }
}

/// What `newAccount` does when the account exists (C++
/// `enum class NewAccountMode : std::uint8_t`, a reflected enum): its
/// number in PSSZ and in a key, its C++ name in JSON (`"keepExisting"`,
/// `"matchExisting"`, `"requireNew"`; the number is read too). Any other
/// number is refused wherever one is read. C++ states that with an
/// invariant, which names the schema node (`Custom{Enum, "NewAccountMode"}`);
/// the id is declared here for the same node.
#[repr(u8)]
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::Key,
    psio::JsonText,
    psio::Serde,
)]
#[serde(rename_all = "camelCase")]
#[psio(custom = "NewAccountMode")]
pub enum NewAccountMode {
    /// An existing account will be unchanged.
    KeepExisting,
    /// If the account already exists, it must match the parameters that
    /// are passed to `newAccount`: idempotent account creation.
    MatchExisting,
    /// The account must not already exist.
    RequireNew,
}

/// `cause` of `ownerChanged`: the owner before asked for this one
/// (`changeOwner`), and the request was settled (`settle`).
pub const OWNER_CHANGED: u8 = 2;

/// The terms an account's owner is changed and recovered under, as
/// `recoveryOf` answers them. The delays are in seconds. Every name is
/// answered the terms [`Recovery::of`] gives, one that is no account too.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Recovery {
    pub account: AccountNumber,
    /// The account that may recover this one, if it has named one.
    pub partner: Option<AccountNumber>,
    /// From a request of the owner (`changeOwner`) to its due time.
    pub changeDelay: u32,
    /// From a partner's notice to its due time.
    pub noticeDelay: u32,
    /// The same for an account under its owner's freeze.
    pub frozenNoticeDelay: u32,
    /// The account's owner froze it (`ownerFreeze`), or, for a
    /// sub-account, the owner of its primary account froze that one.
    /// Read from the primary account's state ([`OWNER_FROZEN`]) when
    /// `recoveryOf` answers.
    pub frozen: bool,
}

impl Recovery {
    /// The terms of an account that has set none and is not frozen: no
    /// partner, and 7, 30 and 90 days.
    pub fn of(account: AccountNumber) -> Self {
        const DAY: u32 = 24 * 60 * 60;
        Recovery {
            account,
            partner: None,
            changeDelay: 7 * DAY,
            noticeDelay: 30 * DAY,
            frozenNoticeDelay: 90 * DAY,
            frozen: false,
        }
    }
}

/// `kind` of a [`Request`]: the account's owner asks for another owner
/// (`changeOwner`).
pub const REQUEST_OWNER_CHANGE: u8 = 0;

/// A change asked for an account that is not in force yet, as `requestsOf`
/// answers it. Nothing of the account changes by a request, and nothing
/// changes when its due time passes: `settle`, which anyone sends from
/// that time on, is what puts it in force.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Request {
    pub account: AccountNumber,
    /// Counted from 1 for each account, and never used again.
    pub id: u32,
    /// [`REQUEST_OWNER_CHANGE`].
    pub kind: u8,
    pub newOwner: Owner,
    /// The block time from which `settle` takes the request.
    pub due: crate::TimePointSec32,
    /// The key `newOwner` names has signed for it: the transaction that
    /// made the request, or one with `acceptOwner` for it.
    pub accepted: bool,
    /// Set while the account is held: the block time at which it was
    /// held. No request is settled then, and at the release `due` moves
    /// out by the time the hold lasted.
    pub heldAt: Option<crate::TimePointSec32>,
}

/// `how` of `requestEnded`: the request was settled and is in force.
pub const REQUEST_SETTLED: u8 = 0;
/// `how` of `requestEnded`: the account's owner cancelled the request.
pub const REQUEST_CANCELLED: u8 = 1;

#[crate::service(name = "accounts", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use super::*;
    use crate::{services::transact::ServiceMethod, AccountNumber, Claim};

    #[action]
    fn init() {
        unimplemented!()
    }

    #[action]
    fn preapproveAcc(name: AccountNumber) {
        unimplemented!()
    }

    #[action]
    fn newAccount(name: AccountNumber, authService: AccountNumber, mode: NewAccountMode) -> bool {
        unimplemented!()
    }

    #[action]
    fn newNamed(name: String, authService: AccountNumber, mode: NewAccountMode) -> bool {
        unimplemented!()
    }

    /// Makes the account `name` as `newAccount` does, under the same
    /// rule for who may make it, with the key `owner` as its owner
    /// (`ownerSequence` 1, `ownerChanged` with `OWNER_CREATED`). `owner`
    /// must be among the claims of the transaction, so the key has
    /// signed it, and must name the code that a verifier allowed for its
    /// type of key holds now. `accounts` holds that code from then on
    /// (`setcode::holdCode`): the owner goes on signing under it whatever
    /// the verifier's account is given later. Aborts for the name of a
    /// sub-account, which takes no owner.
    ///
    /// Answers whether the account was made. An account that exists is
    /// left as it is, its owner too: `mode` decides as for `newAccount`,
    /// and `MatchExisting` also asks that its owner is this key.
    #[action]
    fn newOwned(
        name: AccountNumber,
        authService: AccountNumber,
        mode: NewAccountMode,
        owner: Claim,
    ) -> bool {
        unimplemented!()
    }

    /// The sender, an account with no owner, takes the key `owner` as
    /// its owner, at once (`ownerSequence` 1, `ownerChanged` with
    /// `OWNER_CLAIMED`). The account's auth service decides whether it
    /// is sent, and it is a change of who controls the account: the
    /// owner's key replaces the auth service (`setAuthServ` through
    /// `transact::asOwner`). An auth service that asks more for
    /// `setAuthServ` than for an ordinary action asks the same for this
    /// one (`auth-sig`: the owner key; `auth-multi`: the control rule).
    /// `owner` is held to what `newOwned` holds it to, and its code is
    /// held the same way.
    ///
    /// Aborts if the sender has an owner. Aborts if the sender is held,
    /// whoever calls: a held account takes no owner. Aborts for a
    /// sub-account, whoever is behind the send: it takes no owner, and
    /// the owner of its base account acts for it through the base
    /// account (`asOwner` of `transact::runAs`).
    #[action]
    fn claimOwner(owner: Claim) {
        unimplemented!()
    }

    /// The owner of `account` and its `ownerSequence`. An account that
    /// has no owner, or does not exist, has none and the sequence 0.
    #[action]
    fn ownerOf(account: AccountNumber) -> Ownership {
        unimplemented!()
    }

    /// Whether a transaction that carries `claims` acts as the owner of
    /// `account`: it returns if the account is neither held nor frozen
    /// by its owner ([`OWNER_FROZEN`](super::OWNER_FROZEN)), has a key as
    /// its owner, and that key is among `claims` with the same 32 bytes
    /// of its checker's code hash and the same bytes of the key. It
    /// aborts otherwise, with the reason in words. `transact` asks it
    /// for `asOwner`, where it asks no auth service.
    #[action]
    fn ownerAuth(account: AccountNumber, claims: Vec<Claim>) {
        unimplemented!()
    }

    /// The owner of the sender asks that the key `newOwner` becomes the
    /// account's owner. Sent through `transact::asOwner` and refused on
    /// any other send: the account's auth service cannot ask for it.
    ///
    /// Makes a [`Request`](super::Request) and answers its id. It is due
    /// after the account's `changeDelay` ([`Recovery`](super::Recovery)),
    /// counted from this block's time. It is accepted at once if the new
    /// key signs this transaction too; otherwise the new key accepts it
    /// with `acceptOwner`. The owner stays who it is, with everything it
    /// may do, until the request is settled (`settle`).
    ///
    /// `newOwner` is held to what `claimOwner` holds a key to, but for
    /// its signature: it names the code that a verifier allowed for its
    /// type of key holds now, and `accounts` holds that code from here
    /// on.
    ///
    /// Aborts where the account has a change of owner pending: the owner
    /// cancels that one first (`cancelRequest`). Aborts where the
    /// account is held or frozen by its owner, where it has had every
    /// id a request can have, and where the due time is past the last
    /// time a block can have: neither number is wrapped.
    #[action]
    fn changeOwner(newOwner: Owner) -> u32 {
        unimplemented!()
    }

    /// The key that the request `id` of `target` names as the new owner
    /// accepts it: the key signs this transaction, which anyone sends.
    /// Taken only as an action the transaction itself names, plainly or
    /// through `transact::asOwner`: a call from a service accepts
    /// nothing, so a key accepts only by a transaction that says so.
    ///
    /// Emits `requestAccepted`. A request that is accepted already is
    /// left as it is.
    #[action]
    fn acceptOwner(target: AccountNumber, id: u32) {
        unimplemented!()
    }

    /// The owner of the sender cancels the account's request `id`: it
    /// is removed (`requestEnded` with `REQUEST_CANCELLED`). Sent through
    /// `transact::asOwner` and refused on any other send.
    #[action]
    fn cancelRequest(id: u32) {
        unimplemented!()
    }

    /// Puts the request `id` of `target` in force. Anyone sends it, from
    /// the request's due time on; nothing of the account changes before.
    /// Aborts before that time, for a request its new owner's key has
    /// not accepted, and while the account is held.
    ///
    /// The key becomes the account's owner and the owner before is none
    /// any more: `ownerSequence` moves by one (`ownerChanged` with
    /// `OWNER_CHANGED`), and the request is removed (`requestEnded` with
    /// `REQUEST_SETTLED`).
    ///
    /// NOTHING ELSE OF THE ACCOUNT CHANGES. Its auth service and the
    /// record there, the code it runs, its `authSequence` and so every
    /// sign-in and staged acceptance made before, and the leave of its
    /// sub-accounts to act as it
    /// ([`ACTS_AS_PRIMARY`](super::ACTS_AS_PRIMARY)) are as they were:
    /// whoever sent as the account before still does. The new owner ends
    /// that itself, with `signOut` or by taking the account back
    /// (`setAuthServ`), each through `transact::asOwner`. To leave no
    /// gap it puts them in the transaction that settles, AFTER `settle`:
    /// an owner's entry is judged when its turn comes, and the first
    /// action of a transaction before any of it runs, so `settle` goes
    /// first. Where somebody settled first, that transaction is refused
    /// at its first action (the account has no such request) and all of
    /// it is undone: the new owner then sends its entries alone.
    #[action]
    fn settle(target: AccountNumber, id: u32) {
        unimplemented!()
    }

    /// The terms `account` is changed and recovered under, and whether
    /// its owner froze it; a sub-account is frozen while its primary
    /// account is. Answered for any name: one that is no account has the
    /// terms of an account that has set none.
    #[action]
    fn recoveryOf(account: AccountNumber) -> Recovery {
        unimplemented!()
    }

    /// The requests of `account` that are neither settled nor
    /// cancelled, in the order of their ids.
    #[action]
    fn requestsOf(account: AccountNumber) -> Vec<Request> {
        unimplemented!()
    }

    /// The owner of the sender freezes the account. Sent through
    /// `transact::asOwner` and refused on any other send: the account's
    /// auth service cannot freeze it.
    ///
    /// REFUSED WHILE THE ACCOUNT RUNS CODE. Code is called, not sent as
    /// the account, so no freeze stops it: whoever held a key of the
    /// account before could have given it code that sends what its
    /// caller names, and would go on acting as the frozen account by
    /// calling that code.
    ///
    /// AND WHILE ONE OF ITS SUB-ACCOUNTS RUNS CODE, one that was never
    /// made too (code is set for a sub-account that has no row): the
    /// refusal names the first of them, in the order of their numbers.
    ///
    /// The owner removes all of that code through the entry ahead of
    /// the freeze, in one transaction of two actions: `asOwner` of
    /// `setcode::removeAllCode`, then `asOwner` of this action. The
    /// first is taken whatever code is there, and where there is none
    /// (but for a name the administration flagged as verify code:
    /// `setcode::removeAllCode`): the owner does not list what it saw,
    /// so whoever holds the manager's key does not make the owner's
    /// transaction fail by giving one more sub-account code in the
    /// meantime. THE TRANSACTION IS NOT SEQUENCED: a sequenced one is
    /// held to the account's own sequence whoever signs it
    /// (`useTxSeq`), and whoever holds the manager's key could send as
    /// the account with a higher sequence first. One that is not
    /// sequenced is applied only in a block whose time is below its
    /// expiration and at most 10 seconds before it (one that misses
    /// that is signed again with the owner's key), a producer's run
    /// limit holds for it as for every transaction, and where a chain
    /// has a billing service, whether it is paid for is that service's
    /// to say (`setcode::removeAllCode` has the figures). (The code of
    /// one name alone is removed by that name's own `setcode::setCode`
    /// with no code. For a sub-account the owner makes that send by
    /// `asOwner` of `transact::runAs`, which is refused for a
    /// sub-account that has no row: the owner makes that one first,
    /// `newAccount` through the entry.)
    ///
    /// In this order: it refuses a send that is not the owner's entry;
    /// then an account that runs code; then an account one of whose
    /// sub-accounts runs code; then an account that has no owner.
    ///
    /// Sets [`OWNER_FROZEN`](super::OWNER_FROZEN) in the account's row,
    /// ends each request of the account (`requestEnded` with
    /// `REQUEST_CANCELLED`) and emits `ownerFroze`. From here on nothing
    /// is sent as the account, by its auth service or through its
    /// owner's entry, so no request is made for it; and nobody gives it
    /// code, not by a consent to code the account gave earlier in the
    /// transaction that freezes it either (`codeChanged` refuses a frozen
    /// account). The freeze closes what is SENT as the account to whoever
    /// holds a copy of a key of it. It does not take back what the
    /// account told other services before about its address (a
    /// redirect, a registered server, the entry that names its pages):
    /// those rows stay, and `http-server` asks none of them: a request
    /// served as a frozen account, at its own address or through another
    /// app's (`/proxy/<account>/`), is answered 404 and nothing else.
    /// Sign-ins made before go on reading: the freeze leaves
    /// the account's auth service and `authSequence` as they were (the
    /// removal of code ahead of it moves that number, as every change of
    /// an account's code does).
    ///
    /// THE FREEZE REACHES THE ACCOUNT'S SUB-ACCOUNTS
    /// ([`OWNER_FROZEN`](super::OWNER_FROZEN)). The row of each is left
    /// as it is, and from here on nothing is sent as one (but by the
    /// account `accounts` itself, through `transact::runAs`) and nobody
    /// gives one code: every sub-account, one made after the freeze too. One
    /// that had the leave to act as the account is refused as every
    /// other.
    ///
    /// UNTIL THE TRANSACTION THAT FREEZES IT ENDS, code the account ran
    /// earlier in that transaction still answers a call, though its code
    /// row is gone: a node keeps a service's instance for its
    /// transaction. What that code calls is called as the account. It
    /// gives the account no code and makes no request, and what it does
    /// besides, the owner's key that signed the transaction could have
    /// sent through the entry ahead of the freeze. Code a sub-account
    /// ran earlier in that transaction is the same: it still answers a
    /// call until the transaction ends, and what it calls is called as
    /// the sub-account.
    ///
    /// NO ACTION UNDOES IT. What the owner could undo, a copy of the
    /// owner's key could undo too.
    #[action]
    fn ownerFreeze() {
        unimplemented!()
    }

    /// Makes `authService` the auth service of the sender. In this
    /// order: `setAuthServ` refuses a sender that has no row; then
    /// refuses `accounts` as the auth service; then refuses an auth
    /// service that has no row ("unknown auth service"), before that
    /// service is asked anything; then asks it (`canAuthUserSys`).
    ///
    /// The sender's `authSequence` moves by one. A sub-account that
    /// acted as its primary does so no more; and where the sender is a
    /// primary account, none of its sub-accounts does
    /// ([`ACTS_AS_PRIMARY`](super::ACTS_AS_PRIMARY)).
    ///
    /// The account's auth service decides whether it is sent, as for
    /// any action of the account; the account's owner sends it through
    /// `transact::asOwner`, and so takes the account back from an auth
    /// service that would refuse. A sub-account that acts as the
    /// account never sends it: no action of this service is run on
    /// such a send.
    ///
    /// The record the new auth service keeps for the account is in force
    /// from then on, whoever wrote it, and code the account runs can set
    /// the auth service again. So an owner that takes an account back
    /// writes that record and removes or replaces the code first, in the
    /// same transaction and each through `asOwner`. This action alone
    /// leaves the account to whoever wrote the record or gave the
    /// account its code.
    #[action]
    fn setAuthServ(authService: AccountNumber) {
        unimplemented!()
    }

    /// Records `sequence` as the account's last and returns who decides
    /// for it, as `decider` does (gofractally/psibase#2512). Only
    /// `transact` may call it.
    #[action]
    fn useTxSeq(account: AccountNumber, sequence: u32) -> AccountNumber {
        unimplemented!()
    }

    #[action]
    fn exists(name: AccountNumber) -> bool {
        unimplemented!()
    }

    #[action]
    fn getAccount(name: AccountNumber) -> Option<crate::services::accounts::Account> {
        unimplemented!()
    }

    /// The account's auth service: the service it chose to manage it,
    /// held or not. Whoever asks in order to have a question of
    /// authority answered asks `decider` instead.
    ///
    /// Aborts if the account does not exist.
    #[action]
    fn getAuthOf(account: AccountNumber) -> AccountNumber {
        unimplemented!()
    }

    /// Who decides what may be done as the account: its auth service,
    /// or `accounts` itself while the account is held (`HELD`) or frozen
    /// by its owner (`OWNER_FROZEN`), and, for a sub-account, while its
    /// primary account is frozen by its owner. Every service that asks another
    /// account's auth service for a decision
    /// (`checkAuthSys`, `isAuthSys`, `isRejectSys`, `getDlgsSys`) asks
    /// the service this names.
    ///
    /// Aborts if the account does not exist.
    #[action]
    fn decider(account: AccountNumber) -> AccountNumber {
        unimplemented!()
    }

    /// Moves `name`'s `authSequence` by one where the sender is the
    /// account's auth service; any other sender, or no such account, and
    /// nothing is done. Aborts (`auth sequence exhausted`) where the
    /// number is at its end: it is never wrapped, here or at any other
    /// move of it.
    ///
    /// Where `name` is a primary account, each of its sub-accounts that
    /// acts as it does so no more, and the number of each such
    /// sub-account moves by one too
    /// ([`ACTS_AS_PRIMARY`](super::ACTS_AS_PRIMARY)): at most 255 rows
    /// more are read and written. No abort where one of THOSE numbers
    /// is at its end: that sub-account loses the bit and keeps its
    /// number, since a primary is never locked by a sub-account's row
    /// (`setActAs`).
    #[action]
    fn incAuthSeq(name: AccountNumber) {
        unimplemented!()
    }

    /// Signs the sender out everywhere
    ///
    /// Moves the sender's own `authSequence` by one and says so to the
    /// account (the UI event every write of the number emits). A
    /// sign-in's token is held to the number, so every sign-in of the
    /// account made before this ends, on every node that has the block.
    /// So does what a primary account's sub-accounts did as it: each
    /// that had the bit loses it
    /// ([`ACTS_AS_PRIMARY`](super::ACTS_AS_PRIMARY)), and the primary
    /// gives it again if it wants (`setActAs`).
    /// Aborts if the sender is not an account.
    #[action]
    fn signOut() {
        unimplemented!()
    }

    /// Holds each account: sets `HELD` in its row and emits `froze`
    /// for each account that was not held. Nothing else of the row
    /// changes: the auth service and `authSequence` stay, so sign-ins
    /// made before go on reading. The sender must be `accounts`.
    ///
    /// The time to a request's due time does not run while its account
    /// is held: each [`Request`](super::Request) of the account that has
    /// no mark is marked with this block's time (`heldAt`).
    ///
    /// Aborts if an account does not exist.
    #[action]
    fn freeze(accounts: Vec<AccountNumber>, memo: Option<String>) {
        unimplemented!()
    }

    /// Releases each account that is held: clears `HELD` and emits
    /// `unfroze`. The sender must be `accounts`. The due time of each
    /// [`Request`](super::Request) of the account that has a mark moves
    /// out by the time the hold lasted, and the release aborts where
    /// that is past the last time a block can have, and where a mark is
    /// after this block's time. It clears `HELD`
    /// and no other bit: an account its owner froze
    /// ([`OWNER_FROZEN`](super::OWNER_FROZEN)) is frozen after the
    /// release as it was before.
    #[action]
    fn unfreeze(accounts: Vec<AccountNumber>, memo: Option<String>) {
        unimplemented!()
    }

    /// The auth interface, as `accounts` answers it for an account that
    /// is held or frozen by its owner, and for a sub-account of a frozen
    /// account (see `decider`): no. Asked by
    /// `transact`, which refuses the action on a no, it aborts with the
    /// reason in words; any other asker is answered `false`.
    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
    ) -> bool {
        unimplemented!()
    }

    /// Aborts: `accounts` is no account's auth service.
    #[action]
    fn canAuthUserSys(user: AccountNumber) {
        unimplemented!()
    }

    /// Nobody stands behind a held account.
    #[action]
    fn getDlgsSys(sender: AccountNumber) -> Vec<AccountNumber> {
        unimplemented!()
    }

    /// No set of authorizers is enough for a held account.
    #[action]
    fn isAuthSys(sender: AccountNumber, authorizers: Vec<AccountNumber>) -> bool {
        unimplemented!()
    }

    /// No set of rejecters decides for a held account either: what was
    /// staged as it waits for the release.
    #[action]
    fn isRejectSys(sender: AccountNumber, rejecters: Vec<AccountNumber>) -> bool {
        unimplemented!()
    }

    /// Gives the sub-account `child` the name `label`, in place of the one
    /// it has; the empty label leaves it with none. The sender is the
    /// sub-account's primary account. A label is a name as an account's
    /// is (1 to 24 of `a` to `z`, `0` to `9` and `-`; no `-` first, last
    /// or twice in a row), and no two sub-accounts of one primary have
    /// the same.
    ///
    /// Only the name changes: the sub-account's number, its auth service,
    /// its `authSequence` and its `state` stay, so whatever was signed
    /// for it stands, and the label it had is free at once. The label it
    /// already has writes nothing.
    ///
    /// Aborts, in this order: `expected subaccount`; `only primary may
    /// manage subaccount`; `unknown primary account`; `unknown
    /// subaccount`; `invalid subaccount label`; `invalid subaccount
    /// index` (the row and the label index do not agree); `subaccount
    /// label already exists`.
    #[action]
    fn setSubName(child: AccountNumber, label: String) {
        unimplemented!()
    }

    /// The sub-account of `parent` that has the name `label`, or none
    /// (none also where `parent` is not an account).
    ///
    /// Aborts: `expected primary account` (`parent` is a sub-account, or
    /// no account's number); `invalid subaccount label`; `invalid
    /// subaccount index` (the label index names a sub-account that has no
    /// row, or another label).
    #[action]
    fn getSub(parent: AccountNumber, label: String) -> Option<AccountNumber> {
        unimplemented!()
    }

    /// Lets the sub-account `child` act as its primary account
    /// (`enabled`), or no more: bit 1 of the `state` of its row
    /// ([`ACTS_AS_PRIMARY`](super::ACTS_AS_PRIMARY)). The sender is the
    /// sub-account's primary account. `expectedAuth` and `expectedSeq`
    /// are the auth service and the `authSequence` of the sub-account's
    /// row as the sender read them: the bit is SET for that account and
    /// no other.
    ///
    /// Where the bit is as asked already, nothing is written. Otherwise
    /// the bit and the sub-account's `authSequence`, which moves by one,
    /// are written together, and the sub-account is told.
    ///
    /// To set it, neither account is held, and the sub-account's auth
    /// service says that it takes this (`canActAsSys` of the auth
    /// interface answers `true`; a service that does not have the action
    /// fails the call).
    ///
    /// TO CLEAR IT NEEDS NONE OF THE THREE, AND IS NEVER REFUSED TO THE
    /// PRIMARY for a sub-account that is there. `expectedAuth` and
    /// `expectedSeq` are not looked at: who decides for a sub-account
    /// moves its number when it likes (`incAuthSeq`), and a number that
    /// had to be named would let a sub-account keep the bit for as long
    /// as its number never stood still between the primary's reading
    /// and its action. SO AN OLD WORD TO CLEAR TAKES A LATER BIT: a
    /// word of the primary to clear that lay unsent (an approved
    /// proposal of a shared account, an accepted staged transaction)
    /// takes, when it is run, a bit the primary gave after it. That is
    /// meant; whoever approves such a word and leaves it unsent has
    /// approved it for every later bit of that sub-account, for as long
    /// as the word can be run. And A PRIMARY IS NEVER LOCKED BY A
    /// SUB-ACCOUNT'S ROW: where the sub-account's number is at its end
    /// the bit is cleared and the number is left (nobody is told of a
    /// number), here and at every move of the primary's own number.
    /// Refused there, the primary could not take the bit back, nor
    /// change its keys, its auth service or its code, nor sign out.
    /// Nothing signed for the sub-account's last number is made good by
    /// it: whether an action is run as the primary is read from the
    /// bit, which is gone. WHAT
    /// THE SUB-ACCOUNT ITSELF MADE AT THAT NUMBER IS NOT ENDED THERE,
    /// as it is below the end: its own sign-ins stay good and its own
    /// answers to staged transactions still count (both are the
    /// sub-account's and carry nothing of the primary), and nothing
    /// tells its clients that the bit went (no `AuthSeqMoved` is sent
    /// for a number that is left). One sub-account's bit is taken back
    /// by this action; every sub-account's at once by the primary's
    /// `signOut`.
    ///
    /// The bit lasts while the sender is the account it is now: every
    /// move of the PRIMARY's own `authSequence` (another auth service,
    /// new keys or whatever else its auth service moves the number for,
    /// other code, `signOut`) clears it for every sub-account of the
    /// primary, and the primary sets it again if it wants.
    ///
    /// AFTER A CHANGE OF THE OWNER KEY THAT CAME INTO FORCE BY TIME
    /// (`auth-sig`), SEND `auth-sig`'s `refresh` FOR THE PRIMARY FIRST:
    /// such a change is in force before it is written, and the first
    /// action of `auth-sig` that loads the account's record after it
    /// (one of the account's own, one its recovery partner sends for
    /// the account, or anybody's `refresh`) writes it and moves the
    /// primary's number, once, which ends every bit, one the new owner
    /// key gave in between too.
    ///
    /// WHAT THE PRIMARY GIVES BY IT. A SUB-ACCOUNT YOU LET ACT AS YOU
    /// CAN DO EVERYTHING YOUR ACTIVE KEY CAN: take that as the bound.
    /// Whoever decides for the sub-account (its auth service, and so its
    /// keys or its code) sends actions that are run as the primary, with
    /// nobody asked for a key of the primary's. What holds them
    /// (`transact`):
    ///
    /// - no action of `accounts`, and none of a service that can itself
    ///   act as another account (one whose code holds the privilege:
    ///   `setcode`, `staged-tx` and `transact` among them). So A
    ///   SUB-ACCOUNT ACTING AS ITS PRIMARY CAN NEVER GIVE THE PRIMARY
    ///   CODE: every action to a privileged service is refused. Nor
    ///   does it give the primary another auth service or let another
    ///   sub-account act as it, and it leaves no acceptance of a staged
    ///   transaction as the primary (`staged-tx` would take its word as
    ///   the primary's acceptance and run, as the primary, each staged
    ///   action the primary's auth service lets the primary's own word
    ///   do, `setcode`'s among them);
    /// - only what the primary's own auth service says the primary's own
    ///   word is enough for, with no key shown (`isAuthSys`): not what
    ///   that service keeps for an owner key or a control rule, and
    ///   nothing at all for a primary under a service that never says
    ///   so.
    ///
    /// THE FIRST RULE SHUTS THE SUB-ACCOUNT OUT FOR ITSELF TOO. Every
    /// action its transaction sends is put to it, so while it has the
    /// bit it sends no action to a service that holds the privilege,
    /// not one that would be for itself alone. On a chain that bills
    /// through `virtual-server`, which holds it, the sub-account cannot
    /// reserve disk for itself (`buy_disk`) nor have its fuel taken into
    /// its credit ahead of the work (`refresh_res`), and it goes on
    /// paying for the transactions it sends. Fuel is bought for it as
    /// for any account, by anybody's `tokens` transfer into its fuel
    /// escrow; disk is reserved for it by its primary, which has
    /// `transact` run `buy_disk` as the sub-account (`runAs`), or by
    /// itself once the bit is taken back. THE PRIMARY'S `runAs` IS NO
    /// EVERYDAY ROAD: the auth services that keep a list of control
    /// actions keep it for control (`auth-sig` for the owner key,
    /// `auth-multi` for the approvals of a change of control).
    ///
    /// THE SECOND RULE CAN LEAVE IT ABLE TO DO NOTHING. A primary whose
    /// auth service has no `isAuthSys`, or answers it no for everything
    /// (`auth-none`), leaves a sub-account that has the bit unable to
    /// send any action in a transaction of its own, as the primary or
    /// as itself, until the bit is taken back.
    ///
    /// THE PRIMARY'S QUESTION CARRIES NO GATEWAY BIT. The sub-account's
    /// own auth service is asked as for any transaction, with the bit
    /// that is set where a node's gateway asks; the primary's is asked
    /// `isAuthSys`, which has no such bit. So an auth service that
    /// keeps its account from a node's door (`auth-any`, for an account
    /// with host data) does not keep a sub-account from acting as that
    /// account by a transaction pushed at the same door.
    ///
    /// Within that it is the primary in every other service (its tokens,
    /// and whatever else an app keeps for it), AND IN OTHER ACCOUNTS'
    /// RECORDS, wherever a service takes its sender's word and the
    /// primary's auth service does not keep the action for control: the
    /// primary's seat in a shared account (`auth-multi`: `propose`,
    /// `approve`); its word as the recovery partner of another account,
    /// which gives that account new keys (`auth-sig`: `confirm`,
    /// `unfreeze`, `unfreezeWith`). NOT, FOR A PRIMARY UNDER `auth-sig`
    /// OR `auth-multi`, its place as the definer of a shared account
    /// (`auth-multi`: `setDefiner`) or as a manager (`auth-dyn`:
    /// `set_mgmt`): both services keep both actions for control (their
    /// lists go by service and action, and do not read whose record an
    /// action writes), so the sub-account hands on neither place, and
    /// neither does the primary's active key or the approvals of a
    /// send. A primary under an auth service that keeps no such list
    /// and says yes (`auth-any`) gives the sub-account those two places
    /// too. One thing the active key reaches and this does not:
    /// an account the primary owns under `auth-delg`, where the
    /// primary's auth service goes by keys. `auth-delg`'s `actAs` puts
    /// the keys of the transaction to that service, and the
    /// sub-account's transaction has none of the primary's; `runAs` and
    /// a staged transaction are behind the first rule.
    ///
    /// THE LEAVE IS GIVEN TO WHOEVER DECIDES FOR THE SUB-ACCOUNT. Where
    /// the sub-account's auth service is another account, a change of
    /// THAT account's code or keys leaves the bit as it is: the primary
    /// trusts that account with itself. The bit goes where the
    /// sub-account's own auth service or code changes, and where the
    /// primary's own number moves (above).
    ///
    /// AND IT IS GIVEN BY WHOEVER SPEAKS FOR THE PRIMARY THEN, AND
    /// STAYS WHEN THAT CHANGES WITHOUT THE PRIMARY'S OWN NUMBER: a
    /// primary whose keys are another account's (an owner under
    /// `auth-delg`, a member of a shared account that is itself an
    /// account, a definer of `auth-multi`, a manager under `auth-dyn`,
    /// the code of its auth service) keeps every bit it gave through a
    /// change of those keys
    /// ([`ACTS_AS_PRIMARY`](super::ACTS_AS_PRIMARY)). After such a
    /// change, take the bits back by `signOut`.
    ///
    /// WHAT WAS DONE AS THE PRIMARY STAYS DONE. To clear the bit takes
    /// back nothing: an approval left in a shared account as the primary
    /// counts after it.
    ///
    /// THE PRIMARY IS TOLD NOTHING. That a transaction was applied is
    /// said to the account that sent it, the sub-account (`applied`),
    /// and the proof of a transaction is answered to that account
    /// (`/tx_proof`). Only the transaction says who acted: its action is
    /// traced with the primary as its sender.
    ///
    /// Aborts, in this order: `expected subaccount`; `only primary may
    /// manage subaccount`; `unknown primary account`; `unknown
    /// subaccount`; and, to set the bit only: `stale subaccount
    /// authority` (the row has another auth service or another number
    /// than the sender named), `delegation unavailable` (one of the two
    /// accounts is held), `parent authority unsupported` (the auth
    /// service answered `false`) and `auth sequence exhausted`.
    #[action]
    fn setActAs(
        child: AccountNumber,
        enabled: bool,
        expectedAuth: AccountNumber,
        expectedSeq: u64,
    ) {
        unimplemented!()
    }

    /// `setcode` says that the code `account` runs changed: other code,
    /// its first, or none any more. The account's `authSequence` moves by
    /// one, as at every change of who the account is, and its
    /// `ACTS_AS_PRIMARY` bit is cleared; the account is told (the UI
    /// event of every move of the number). That account's row is
    /// written, and, where it is a primary account, the row of each of
    /// its sub-accounts that acted as it, which does so no more
    /// ([`ACTS_AS_PRIMARY`](super::ACTS_AS_PRIMARY)): no account that
    /// names it as its auth service is
    /// touched. An account that has no row (a service of a chain's
    /// first block, before `init`) has no number to move, and nothing is
    /// written.
    ///
    /// REFUSED FOR AN ACCOUNT ITS OWNER FROZE
    /// ([`OWNER_FROZEN`](super::OWNER_FROZEN)) AND FOR EACH OF ITS
    /// SUB-ACCOUNTS, one that has no row too: `setcode` then undoes the
    /// change of code whole, whoever sent it and by whichever of its
    /// actions. So a frozen account and its sub-accounts are given no
    /// code: not by a send as the account, which is refused before, and
    /// not by another account that uses up a consent
    /// (`setcode::authCode`, which a primary account gives for its
    /// sub-account too) given earlier in the transaction that freezes
    /// the account.
    ///
    /// Aborts: `only setcode may report code changes`; `<account> is
    /// frozen by its owner: the code it runs is not changed`; `<account>
    /// is a sub-account of <primary>, which is frozen by its owner: the
    /// code it runs is not changed`; `auth sequence exhausted`.
    #[action]
    fn codeChanged(account: AccountNumber) {
        unimplemented!()
    }

    #[event(history)]
    fn froze(account: AccountNumber, memo: Option<String>) {}

    #[event(history)]
    fn unfroze(account: AccountNumber, memo: Option<String>) {}

    /// The owner of `account` changed: `owner` is its owner from here
    /// on and `ownerSequence` the number of this change. `cause`:
    /// `OWNER_CREATED`, `OWNER_CLAIMED` or `OWNER_CHANGED`. The service
    /// says the same to the account alone in a UI event of the same
    /// members (`OwnerChanged`, bit 4).
    #[event(history)]
    fn ownerChanged(account: AccountNumber, ownerSequence: u64, owner: Option<Owner>, cause: u8) {}

    /// A request was made for `account`: `kind` as in
    /// [`Request`](super::Request), due at `due`. Each of the three
    /// events of a request is also said to the account alone in a UI
    /// event of the same members (`RequestMade`, bit 5;
    /// `RequestAccepted`, bit 6; `RequestEnded`, bit 7).
    #[event(history)]
    fn requestMade(account: AccountNumber, id: u32, kind: u8, due: crate::TimePointSec32) {}

    /// The key the request names as the new owner accepted it.
    #[event(history)]
    fn requestAccepted(account: AccountNumber, id: u32) {}

    /// The request is no more. `how`: `REQUEST_SETTLED` or
    /// `REQUEST_CANCELLED`.
    #[event(history)]
    fn requestEnded(account: AccountNumber, id: u32, how: u8) {}

    /// The owner of `account` froze it (`ownerFreeze`). The service says
    /// the same to the account alone in a UI event of the same member
    /// (`OwnerFroze`, bit 8).
    #[event(history)]
    fn ownerFroze(account: AccountNumber) {}
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}

/// THE NAMES OF AN ACCOUNT TAKE THE ROW OF ITS PRIMARY ACCOUNT AND NO
/// OTHER. With the right row they are what they are; with the row of
/// another primary account, with the sub-account's own row, or with a
/// sub-account's row for a primary account, each of the two is refused,
/// whether or not the sub-account has a label: no text is made of a name
/// that is not the account's.
#[test]
fn a_name_is_made_from_the_row_of_the_accounts_primary_alone() {
    const REFUSED: &str = "not the row of the account's primary account";
    let row = |number: &str, name: &str| Account {
        accountNum: number.parse().unwrap(),
        authService: "auth-any".parse().unwrap(),
        authSequence: 0,
        txSequence: 0,
        fullName: crate::pack_account_name(name),
        state: 0,
    };
    let (alice, bob) = (row("alice", "alice"), row("bob", "bob"));
    let (plain, named) = (row("bob+2", ""), row("bob+2", "pit"));
    let other = row("bob+3", "alice");

    // The right row
    assert_eq!(bob.numbered_name(&bob), "bob");
    assert_eq!(bob.display_name(&bob), "bob");
    assert_eq!(plain.numbered_name(&bob), "bob+2");
    assert_eq!(plain.display_name(&bob), "bob+2");
    assert_eq!(named.numbered_name(&bob), "bob+2");
    assert_eq!(named.display_name(&bob), "bob/pit");
    // (a label that is another account's name is no part of the number)
    assert_eq!(other.numbered_name(&bob), "bob+3");
    assert_eq!(other.display_name(&bob), "bob/alice");

    // Any other row
    let refused = |of: &Account, with: &Account| {
        for shown in [false, true] {
            let made = std::panic::catch_unwind(|| {
                if shown {
                    of.display_name(with)
                } else {
                    of.numbered_name(with)
                }
            });
            let words = made.expect_err("a name was made from a wrong row");
            assert_eq!(words.downcast_ref::<&str>(), Some(&REFUSED));
        }
    };
    for sub in [&plain, &named, &other] {
        // another primary account's row, and a sub-account's own
        refused(sub, &alice);
        refused(sub, sub);
        refused(sub, &plain);
    }
    // a primary account: another's row, and the row of its sub-account
    refused(&bob, &alice);
    refused(&bob, &named);
}
