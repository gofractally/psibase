//! Every state change of the token service (gofractally/psibase#2404,
//! `ONE-TRANSFER-DESIGN.md`).
//!
//! ONE RULE MOVES FUNDS: [`transfer`], from one address to another,
//! checked in two halves that do not know of each other: may these funds
//! LEAVE `from` ([`leave`]), and what happens when they ARRIVE at `to`
//! ([`arrive`]: they land, they wait, or the transfer is refused). Mint
//! is that rule from the issuer's unissued address, burn that rule to
//! the issuer's retired address; accepting, refusing and cancelling a
//! transfer that waits are that rule out of its temporary escrow; what
//! was "recall" is that rule used by the issuer's right.
//!
//! WHAT IS READ: each row at most once in an action ([`Work`]), by its
//! whole key; no range call. Every transfer reads the token's record
//! first (its issuer and settings), then the rows of its addresses.

use crate::events::{Audience, Event};
use crate::ledger::{claimable, Addr, Ask, Ledger, Reply, Row, Token, Totals, Words};
use crate::log::{self, Change, Entry, Seq};
use crate::name::TokenName;
use crate::stats::{self, DayTotals, Stats};
use crate::{
    flag, kind, orders, proxy, terms, token_flag, Account, Amount, Error, Handle, Holder, Result,
    State, Tid, MAX_CANCEL_DAYS, MAX_DATA, MAX_DESCRIPTION, MAX_DESCRIPTION_CHARS,
    MAX_DISPLAY_NAME, MAX_KIND_NAME, MAX_MEMO, MAX_PRECISION, MAX_RIM, MAX_SWEEP,
};

/// One thing a `Sweep` removes of a cancelled token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SweepItem {
    /// The row of an address, whatever it holds.
    Row(Addr),
    /// What `trustee` offers for a kind.
    Offer { trustee: Account, kind: u8 },
    /// What the issuer recorded for an account.
    Holder(Account),
    /// The token's record, its totals and its icon: when no funds of the
    /// token are left.
    Record,
}

/// WHAT AN ACTION ANSWERS ([`execute`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Done {
    /// Nothing to say: also a proxied transfer the issuer's service did in
    /// the built-in's place (nothing moved here, so it has no number).
    Nothing,
    /// The number of the token created.
    Token(Tid),
    /// THE NUMBER OF THE TRANSFER (`log::Seq`): its id, the key of its log
    /// entry and, where it waits, the tag of the address it waits at.
    Transfer(Seq),
    /// How many expired log entries `CleanLog` removed.
    Cleaned(u32),
}

impl Done {
    /// The token's number, of an action that created one.
    pub const fn token(self) -> Option<Tid> {
        match self {
            Done::Token(id) => Some(id),
            _ => None,
        }
    }
    /// The transfer's number, of an action that moved funds here.
    pub const fn transfer(self) -> Option<Seq> {
        match self {
            Done::Transfer(seq) => Some(seq),
            _ => None,
        }
    }
}

/// HOW AN ACTION THAT CAN BE PROXIED IS RUN.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// As anybody calls it: where the token proxies the action's group,
    /// the issuer is asked first.
    Ask,
    /// The built-in, without asking: after the issuer answered
    /// "continue", and for the acts that are never proxied.
    Plain,
    /// A BASE ACTION: the built-in, never proxied, for the token's issuer
    /// only and only while the group is proxied.
    Base,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// A new token, issued by the sender, for good. Gives its number.
    /// `flags`: the `token_flag` settings it starts with; the one that
    /// lets the issuer read every balance and transfer of the token
    /// (`ISSUER_SEES_ALL`) is given here or never.
    /// `may_proxy`: the `proxy` groups of actions the issuer may come to
    /// route to its own service; given here or never.
    Create {
        precision: u8,
        max_issued: Amount,
        flags: u8,
        may_proxy: u8,
    },
    /// ALIAS: a transfer from `{sender, sender, UNISSUED}` to the
    /// sender's own balance. Only the issuer is that address's trustee.
    Mint {
        token: Tid,
        amount: Amount,
        memo: String,
    },
    /// ALIAS: a transfer from the sender's own balance to `{issuer,
    /// issuer, RETIRED}`.
    Burn {
        token: Tid,
        amount: Amount,
        memo: String,
    },
    /// THE RULE. Moves `amount` of `token` from one address to another;
    /// `flags` are `flag` bits.
    ///
    /// `terms`: THE TERMS THIS TRANSFER EXPECTS THE DESTINATION TO HAVE,
    /// creating it so if the sender is the one who creates it; 0 states
    /// nothing (no row has the terms 0: an escrow lets at least one
    /// party withdraw, and only retired has neither). Stated, and `to`
    /// an escrow:
    /// - a row that exists must have exactly these terms;
    /// - a row a deposit opens under its trustee's offer must open with
    ///   exactly these (what a depositor was shown is what is enforced;
    ///   and a trustee does not open a row on terms its own offer
    ///   denies);
    /// - a row its TRUSTEE opens where it offers nothing for the kind
    ///   OPENS WITH THESE TERMS (with none stated: either party takes
    ///   from it). One transfer sets an escrow up on chosen terms.
    /// To an own balance or to retired it is not looked at.
    Transfer {
        token: Tid,
        from: Addr,
        to: Addr,
        amount: Amount,
        memo: String,
        data: Vec<u8>,
        flags: u8,
        terms: u8,
    },
    /// ACCEPTING A TOKEN: the sender agrees to the token's issuer's
    /// terms. It is what lets an account hold the token as a trustee at
    /// all, its own balance and anything it holds for others; it opens
    /// the sender's own balance row, which is never removed and is the
    /// record of it. Where the token's issuer chooses its holders, the
    /// issuer must have approved the sender in advance or approve now.
    Accept { token: Tid },
    /// THE ISSUER'S SAY OVER WHO HOLDS ITS TOKEN, IN ADVANCE: the issuer
    /// records that `account` is approved or rejected, or (`None`) takes
    /// the record away. It binds an account that has not yet accepted
    /// the token and does nothing to what an account already holds.
    /// The service has a verb for each: `allowHolder` (approved),
    /// `denyHolder` (rejected), `forgetHolder` (`None`).
    SetHolder {
        token: Tid,
        account: Account,
        holder: Option<Holder>,
    },
    /// Not a transfer. What happens to strangers' deposits of this token
    /// into the sender's balance from now on (held under their sender,
    /// landing, refused): the arrival bits of its own address. For an
    /// account that has accepted the token.
    SetState { token: Tid, state: State },
    /// Not a transfer. The sender, as a trustee, offers escrows of a
    /// kind in this token to anyone, on these terms; `None` withdraws the
    /// offer. Escrows already opened keep the terms they opened with.
    SetOffer {
        token: Tid,
        kind: u8,
        terms: Option<u8>,
    },
    /// Not a transfer. Sets or clears the sender's own standing order
    /// for merkle events on the row at `addr`: the trustee the
    /// trustee's, the beneficiary the beneficiary's. Where there is no
    /// row and the sender is the address's trustee, setting the order
    /// OPENS the row, empty: this is how an escrow is set up before it
    /// is funded. `terms`: the terms it opens with, if the trustee
    /// gives them. THE TRUSTEE ALSO OPENS A ROW EMPTY WITH NO ORDER ON
    /// IT: `on` false with terms stated, which must keep the row at zero
    /// (`terms::KEEP_ZERO`).
    SetOrder {
        token: Tid,
        addr: Addr,
        on: bool,
        terms: Option<u8>,
    },
    /// Not a transfer. The issuer sets or clears the freeze bit of the
    /// row at `addr`.
    Freeze {
        token: Tid,
        addr: Addr,
        frozen: bool,
    },
    /// THE ISSUER GIVES RIGHTS UP, FOR GOOD: turns settings of the token
    /// on. `setting`: the `token_flag` bits to turn on (their VALUES, as
    /// `Create` takes them): any of `UNRECALLABLE`, `UNFREEZABLE`,
    /// `UNCANCELLABLE`, one or several. A bit that is on already is
    /// nothing new. Nothing turns a setting off: there is no such
    /// argument. Issuer only.
    SetTokenConf { token: Tid, setting: u8 },
    /// THE TOKEN'S ICON: the handle of an image in the content store
    /// (`crate::Handle`). Issuer only; it sets the first icon and
    /// replaces one. Refused where the 36 bytes are no content id. The
    /// handle the token has already changes nothing.
    SetIcon { token: Tid, handle: Handle },
    /// Takes the token's icon away. Issuer only; refused where it has
    /// none.
    RemoveIcon { token: Tid },
    /// THE ISSUER'S NAME OF ITS TOKEN (`crate::name`): given once, by
    /// the issuer, at any time after the token is created; unique for
    /// the issuer; never changed. Never proxied.
    SetName { token: Tid, name: TokenName },
    /// THE DISPLAY DATA (gofractally/psibase#2987): what a wallet shows
    /// beside a token's unique name, registered here so that no issuer's
    /// or keeper's code has to be asked for it. Each of the four is kept
    /// in a table of its own that no transfer reads. Never proxied.
    ///
    /// WHAT THE TOKEN IS, IN ITS ISSUER'S WORDS: a display name (at most
    /// `MAX_DISPLAY_NAME` bytes), a description (at most
    /// `MAX_DESCRIPTION_CHARS` characters) and the words on its coin's
    /// rim (at most `MAX_RIM` bytes), each one line of text, all three
    /// given together. An empty text is none; all three empty removes
    /// the row. Issuer only. The same texts again change nothing.
    Describe {
        token: Tid,
        display_name: String,
        description: String,
        rim: String,
    },
    /// THE SENDER'S MARK: the handle of an image in the content store,
    /// under `SetIcon`'s rule (a content id; the store has the file; at
    /// most `MAX_ICON_BYTES`). Any account, for itself: it is the back
    /// of the coins of the tokens that account issues. The handle the
    /// account has already changes nothing.
    SetMark { handle: Handle },
    /// Takes the sender's mark away; refused where it has none.
    RemoveMark,
    /// WHAT THE SENDER CALLS THE ACCOUNTS OF A KIND IT KEEPS: the sender
    /// is the trustee, and names only its own kinds, from
    /// `kind::FIRST_FREE` up (the kinds below are the token rule's). At
    /// most `MAX_KIND_NAME` bytes, one line of text; empty takes the
    /// name away. The same name again changes nothing.
    NameKind { kind: u8, name: String },
    /// THE TWO TOKENS A TOKEN STANDS FOR (a pool's share): `a` and `b`
    /// are tokens that exist, neither is `token`, and they are not the
    /// same token. Both 0 takes them away. Issuer only. The same two
    /// again change nothing.
    SetHalves { token: Tid, a: Tid, b: Tid },
    /// `Create` and `SetName` as one act: a token that has its name from
    /// the start. All of it or none.
    CreateNamed {
        precision: u8,
        max_issued: Amount,
        flags: u8,
        may_proxy: u8,
        name: TokenName,
    },
    /// ISSUER OVERRIDES. The groups of actions (`proxy` bits) routed to
    /// the issuer's service from now on; within what the token may proxy.
    /// Issuer only.
    SetProxies { token: Tid, proxies: u8 },
    /// The issuer gives up, for good, the right to proxy these groups.
    GiveUpProxy { token: Tid, bits: u8 },
    /// THE BASE ACTIONS: the built-in rule, never proxied, run as the
    /// token's issuer. Authenticated only as sender == the token's
    /// issuer, and refused unless the token proxies the action's group.
    BaseTransfer {
        token: Tid,
        from: Addr,
        to: Addr,
        amount: Amount,
        memo: String,
        data: Vec<u8>,
        flags: u8,
        terms: u8,
    },
    /// `SetOrder` as a base action: the built-in, as the issuer, while
    /// the token proxies `SET_UP`.
    BaseSetOrder {
        token: Tid,
        addr: Addr,
        on: bool,
        terms: Option<u8>,
    },
    /// `SetOffer` as a base action, likewise.
    BaseSetOffer {
        token: Tid,
        kind: u8,
        terms: Option<u8>,
    },
    /// The issuer's own account of a movement of a token whose transfers
    /// it runs: emitted as this service's transfer event for that token,
    /// marked `flag::BY_ISSUER`. It changes no row and is never proven.
    IssuerEvent {
        token: Tid,
        from: Addr,
        to: Addr,
        amount: Amount,
        memo: String,
        data: Vec<u8>,
    },
    /// THE ISSUER'S LIST OF EVERY TRANSFER OF ITS TOKEN, turned on or off
    /// (`token_flag::KEEPS_HISTORY`). Issuer only, and only for a token
    /// created to let its issuer see all. Entries are listed from the
    /// moment it is on; turning it off removes none.
    SetHistory { token: Tid, on: bool },
    /// Removes up to `n` (at most `log::MAX_CLEAN`) expired entries of the
    /// history log, oldest first. Anyone.
    CleanLog { n: u32 },
    /// CANCELLING THE ISSUANCE, for good: from now on every action of
    /// the token is refused, for everybody, and what is stored of it is
    /// swept: by the issuer at once, by anyone after `days` (0 to 30).
    Cancel { token: Tid, days: u8 },
    /// Removes what is stored of a cancelled token, the items named.
    Sweep { token: Tid, items: Vec<SweepItem> },
}

/// Runs one action as `sender`. (`_service`, the token service's own
/// account, is no longer looked at: no rule names it.) On `Err` the caller must discard everything the ledger was
/// told to do: on chain the transaction aborts.
pub fn execute<L: Ledger>(
    l: &mut L,
    _service: Account,
    sender: Account,
    action: &Action,
) -> Result<Done> {
    let m = Mode::Ask;
    match action {
        Action::Create {
            precision,
            max_issued,
            flags,
            may_proxy,
        } => create(l, sender, *precision, *max_issued, *flags, *may_proxy).map(Done::Token),
        // (A mint is the issuer's own act: never proxied.)
        Action::Mint {
            token,
            amount,
            memo,
        } => {
            let (from, to) = (Addr::unissued(sender), Addr::own(sender));
            transfer(
                l,
                sender,
                *token,
                Some(&from),
                Some(&to),
                *amount,
                memo,
                &[],
                0,
                0,
                Mode::Plain,
            )
        }
        Action::Burn {
            token,
            amount,
            memo,
        } => transfer(l, sender, *token, None, None, *amount, memo, &[], 0, 0, m),
        Action::Transfer {
            token,
            from,
            to,
            amount,
            memo,
            data,
            flags,
            terms,
        } => transfer(
            l,
            sender,
            *token,
            Some(from),
            Some(to),
            *amount,
            memo,
            data,
            *flags,
            *terms,
            m,
        ),
        Action::BaseTransfer {
            token,
            from,
            to,
            amount,
            memo,
            data,
            flags,
            terms,
        } => transfer(
            l,
            sender,
            *token,
            Some(from),
            Some(to),
            *amount,
            memo,
            data,
            *flags,
            *terms,
            Mode::Base,
        ),
        Action::SetHolder {
            token,
            account,
            holder,
        } => set_holder(l, sender, *token, *account, *holder),
        Action::Accept { token } => accept(l, sender, *token, m),
        Action::SetState { token, state } => set_state(l, sender, *token, *state),
        Action::SetOffer { token, kind, terms } => set_offer(l, sender, *token, *kind, *terms, m),
        Action::SetOrder {
            token,
            addr,
            on,
            terms,
        } => set_order(l, sender, *token, addr, *on, *terms, m),
        Action::BaseSetOffer { token, kind, terms } => {
            set_offer(l, sender, *token, *kind, *terms, Mode::Base)
        }
        Action::BaseSetOrder {
            token,
            addr,
            on,
            terms,
        } => set_order(l, sender, *token, addr, *on, *terms, Mode::Base),
        Action::Freeze {
            token,
            addr,
            frozen,
        } => freeze(l, sender, *token, addr, *frozen),
        Action::SetTokenConf { token, setting } => set_token_conf(l, sender, *token, *setting),
        Action::SetIcon { token, handle } => set_icon(l, sender, *token, handle),
        Action::RemoveIcon { token } => remove_icon(l, sender, *token),
        Action::Describe {
            token,
            display_name,
            description,
            rim,
        } => describe(l, sender, *token, display_name, description, rim),
        Action::SetMark { handle } => set_mark(l, sender, handle),
        Action::RemoveMark => remove_mark(l, sender),
        Action::NameKind { kind, name } => name_kind(l, sender, *kind, name),
        Action::SetHalves { token, a, b } => set_halves(l, sender, *token, *a, *b),
        Action::SetName { token, name } => set_name(l, sender, *token, name),
        Action::CreateNamed {
            precision,
            max_issued,
            flags,
            may_proxy,
            name,
        } => {
            // (Before anything is written: the number must be a name's
            // code, and the name must be free.)
            require(name.is_code(), Error::BadName)?;
            require(l.named(sender, name).is_none(), Error::NameTaken)?;
            let id = create(l, sender, *precision, *max_issued, *flags, *may_proxy)?;
            name_it(l, id, sender, name, *flags);
            Ok(Done::Token(id))
        }
        Action::SetProxies { token, proxies } => set_proxies(l, sender, *token, *proxies, 0),
        Action::GiveUpProxy { token, bits } => set_proxies(l, sender, *token, 0, *bits),
        Action::IssuerEvent {
            token,
            from,
            to,
            amount,
            memo,
            data,
        } => issuer_event(l, sender, *token, from, to, *amount, memo, data),
        Action::SetHistory { token, on } => set_history(l, sender, *token, *on),
        Action::CleanLog { n } => {
            let now = log::seconds(l.sequence());
            Ok(Done::Cleaned(l.clean_log(now, *n)))
        }
        Action::Cancel { token, days } => cancel(l, sender, *token, *days),
        Action::Sweep { token, items } => sweep(l, sender, *token, items),
    }
}

// ---- helpers ----

/// A token's record, for an action that changes something: a token whose
/// issuance was cancelled takes no action from anybody.
pub(crate) fn get_token<L: Ledger>(l: &L, id: Tid) -> Result<Token> {
    let t = l.token(id).ok_or(Error::TokenNotFound)?;
    require(t.live(), Error::Cancelled)?;
    Ok(t)
}

/// THE GATE OF AN ACTION THAT CAN BE PROXIED, passed right after the
/// token's record is read and before anything else is: a base action is
/// the issuer's alone and only while the group is proxied; any other call
/// of a proxied group asks the issuer. `Ok(None)`: go on with the
/// built-in. `Ok(Some(reply))`: the issuer answered; on `Continue` the
/// caller STARTS AGAIN FROM ITS FIRST READ in `Mode::Plain`, using
/// nothing it has read so far.
fn gate<L: Ledger>(
    l: &mut L,
    t: &Token,
    sender: Account,
    group: u8,
    mode: Mode,
    question: impl FnOnce() -> Ask,
) -> Result<Option<Reply>> {
    match mode {
        Mode::Plain => Ok(None),
        Mode::Base => {
            require_owner(t, sender)?;
            require(t.proxies & group != 0, Error::NotProxied)?;
            Ok(None)
        }
        Mode::Ask if t.proxies & group != 0 => l.ask(t.issuer, t.id, &question()).map(Some),
        Mode::Ask => Ok(None),
    }
}

pub(crate) fn require(ok: bool, error: Error) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(error)
    }
}

pub(crate) fn check_memo(memo: &str) -> Result<()> {
    require(memo.len() <= MAX_MEMO, Error::MemoTooLong)
}

/// The issuer is the account the token row names: the one that created
/// the token.
pub(crate) fn require_owner(token: &Token, account: Account) -> Result<()> {
    require(token.issuer == account, Error::NotOwner)
}

/// An address is two accounts and a kind. A tag needs a kind: with none,
/// `trustee.beneficiary` is the only escrow there is. Unissued and
/// retired are one address each per token: `{issuer, issuer, kind}`.
pub(crate) fn check_addr(a: &Addr) -> Result<()> {
    require(a.trustee != 0 && a.beneficiary != 0, Error::BadAddress)?;
    require(a.tag == 0 || a.kind != kind::NONE, Error::BadAddress)?;
    // (Kinds between the rule's own and the trustees' are reserved.)
    require(
        a.kind <= kind::RETIRED || a.kind >= kind::FIRST_FREE,
        Error::BadAddress,
    )?;
    require(
        !a.is_of_token() || (a.trustee == a.beneficiary && a.tag == 0),
        Error::BadAddress,
    )
}

/// One row as an action has it: as it was stored, and as it is by now.
struct Slot {
    addr: Addr,
    /// As it was read: `None` is no row.
    was: Option<Row>,
    now: Option<Row>,
}

/// The slot at an index `Work::slot` gave. (The one place the rows are
/// indexed: each place that can stop the service has a record in its
/// data.)
fn slot_at(rows: &mut [Slot], i: usize) -> &mut Slot {
    &mut rows[i]
}

/// READ ONCE, WRITTEN ONCE. The rows and the token row one action
/// touches. An address can be met several times in one transfer (the
/// row funds leave, the beneficiary's own balance asked whether it
/// rejects the token, the temporary escrow); each row is read from the
/// ledger the first time and from here after that, and written once at
/// the end, as it is then (gofractally/psibase#2402).
struct Work<'a, L: Ledger> {
    l: &'a mut L,
    token: Tid,
    /// The token row, if this action has read it: `Some(None)` is "read,
    /// and there is no such token".
    t: Option<Option<Token>>,
    /// The token's totals, if this action has read them.
    totals: Option<Totals>,
    totals_changed: bool,
    rows: Vec<Slot>,
}

impl<'a, L: Ledger> Work<'a, L> {
    fn new(l: &'a mut L, token: Tid, t: Option<Token>) -> Self {
        Work {
            l,
            token,
            t: t.map(Some),
            totals: None,
            totals_changed: false,
            rows: Vec::new(),
        }
    }
    /// The slot of the row at `addr`, read if this action has not yet.
    fn slot(&mut self, addr: &Addr) -> usize {
        match self.rows.iter().position(|s| s.addr == *addr) {
            Some(i) => i,
            None => {
                let row = self.l.row(self.token, addr);
                self.rows.push(Slot {
                    addr: *addr,
                    was: row,
                    now: row,
                });
                self.rows.len() - 1
            }
        }
    }
    fn row(&mut self, addr: &Addr) -> Option<Row> {
        let i = self.slot(addr);
        slot_at(&mut self.rows, i).now
    }
    fn peek_token(&mut self) -> Option<Token> {
        *self.t.get_or_insert_with(|| self.l.token(self.token))
    }
    fn tok(&mut self) -> Result<Token> {
        self.peek_token().ok_or(Error::TokenNotFound)
    }
    fn totals(&mut self) -> Totals {
        if self.totals.is_none() {
            self.totals = Some(self.l.totals(self.token));
        }
        self.totals.unwrap()
    }
    fn set_totals(&mut self, totals: Totals) {
        self.totals = Some(totals);
        self.totals_changed = true;
    }
    /// THE ISSUER'S RIGHT. Whether `sender` acts with the rights implied
    /// for the issuer on every address of its token: it is the account
    /// the token row names, and the token has not denied the right
    /// (`token_flag::UNRECALLABLE`). Reads the token row, so it is asked
    /// only where a party's own rights do not already allow the act.
    fn right(&mut self, sender: Account) -> bool {
        self.peek_token()
            .is_some_and(|t| t.issuer == sender && t.flags & token_flag::UNRECALLABLE == 0)
    }
    /// WHOM A FREEZE BINDS: everybody but the issuer acting by its
    /// right. Asked only when a frozen row is met.
    fn freeze_binds(&mut self, sender: Account) -> bool {
        !self.right(sender)
    }
    /// Whether the account has an own balance of this token, or exists
    /// at all: funds are not sent to a name that is nobody's.
    fn known(&mut self, account: Account) -> bool {
        self.row(&Addr::own(account)).is_some() || self.l.account_exists(account)
    }
    /// Writes what changed: the rows in the order they were first looked
    /// for, then the token's totals. A row that is empty by the removal rule
    /// (`Row::is_empty`) is removed.
    ///
    /// Gives how many more accounts hold the token now (fewer: negative):
    /// an own balance that went from nothing to something, or back.
    fn finish(self) -> i32 {
        let mut holders = 0;
        for slot in &self.rows {
            let now = slot.now.filter(|row| !row.is_empty(&slot.addr));
            if now != slot.was {
                self.l
                    .set_row(self.token, &slot.addr, now.as_ref(), slot.was.is_some());
            }
            if slot.addr.is_own() {
                let (had, has) = (
                    slot.was.is_some_and(|r| r.amount > 0),
                    now.is_some_and(|r| r.amount > 0),
                );
                holders += has as i32 - had as i32;
            }
        }
        if self.totals_changed {
            if let Some(totals) = &self.totals {
                self.l.set_totals(self.token, Some(totals));
            }
        }
        holders
    }
}

/// THE TOKEN'S TOTALS AFTER A MOVEMENT (`crate::stats`): the record is
/// written once, where the movement counts or the number of holders
/// changed, and at the first counted movement of a new day the totals of
/// the day that closed are put into one event.
fn count<L: Ledger>(
    l: &mut L,
    record: &Token,
    from: &Addr,
    to: &Addr,
    amount: Amount,
    holders: i32,
    seq: Seq,
) {
    let what = stats::counted(from, to);
    // (Issued or retired by this movement: the supply's two totals are
    // in the day's event too.)
    let (issues, retires) = (from.kind == kind::UNISSUED, to.kind == kind::RETIRED);
    if what == stats::Counted::No && holders == 0 && !issues && !retires {
        return;
    }
    let mut t = *record;
    if what != stats::Counted::No || issues || retires {
        // (The day is the day of the movement's own number: its block's.)
        let today = stats::day_of(log::seconds(seq));
        if let Some((day, closed)) = t.stats.add(what, amount, today, issues || retires) {
            // What was issued and retired by the close of that day: the
            // token's totals, less this movement's own part.
            let now = l.totals(t.id);
            let totals = DayTotals {
                transfers: closed.transfers,
                volume: closed.volume,
                moves: closed.moves,
                moved: closed.moved,
                holders: closed.holders,
                issued: now.issued - if issues { amount } else { 0 },
                retired: now.retired - if retires { amount } else { 0 },
            };
            // THE DAY'S ROW, written once, by this first counted movement
            // of a later day (whose sender pays for it).
            l.close_day(t.id, day, &totals, log::seconds(seq));
            l.emit(
                Audience::Public,
                Event::DayClosed {
                    token: t.id,
                    day,
                    transfers: totals.transfers,
                    volume: totals.volume,
                    moves: totals.moves,
                    moved: totals.moved,
                    holders: totals.holders,
                    issued: totals.issued,
                    retired: totals.retired,
                },
            );
        }
    }
    t.stats.holders = t.stats.holders.saturating_add_signed(holders);
    if t.stats != record.stats {
        l.set_token(&t);
    }
}

pub(crate) fn emit_supply<L: Ledger>(l: &mut L, token: Tid, totals: &Totals) {
    l.emit(
        Audience::Public,
        Event::Supply {
            token,
            issued: totals.issued,
            retired: totals.retired,
        },
    );
}

/// The accounts an event about these addresses is for.
pub(crate) fn readers(addresses: &[&Addr]) -> Audience {
    let mut accounts: Vec<Account> = Vec::new();
    for a in addresses {
        accounts.push(a.trustee);
        accounts.push(a.beneficiary);
    }
    accounts.sort_unstable();
    accounts.dedup();
    Audience::of(&accounts)
}

// ---- tokens ----

/// THE ISSUER IS THE ACCOUNT THAT CREATES THE TOKEN, FOR GOOD: nothing
/// here or anywhere changes it. Creating a token is accepting it: the
/// creator's balance (its treasury) is opened, with the event of an
/// acceptance.
fn create<L: Ledger>(
    l: &mut L,
    sender: Account,
    precision: u8,
    max_issued: Amount,
    flags: u8,
    may_proxy: u8,
) -> Result<Tid> {
    require(precision <= MAX_PRECISION, Error::BadPrecision)?;
    require(max_issued > 0, Error::ZeroAmount)?;
    require(flags & !token_flag::ALL == 0, Error::BadFlag)?;
    history_needs_sees_all(flags)?;
    require(may_proxy & !proxy::ALL == 0, Error::BadProxy)?;
    proxied_keeps_rights(flags, may_proxy)?;
    let mut config = l.config();
    let id = config
        .last_token
        .checked_add(1)
        .ok_or(Error::TooManyTokens)?;
    config.last_token = id;
    l.set_config(&config);
    l.set_token(&Token {
        id,
        precision,
        flags,
        proxies: 0,
        may_proxy,
        issuer: sender,
        max_issued,
        cancelled: 0,
        stats: Stats::default(),
    });
    l.set_totals(id, Some(&Totals::default()));
    l.list_issued(sender, id);
    change(l, id, Change::Created, max_issued, sender, flags);
    l.emit(
        Audience::Public,
        Event::TokenCreated {
            token: id,
            precision,
            max_issued,
            issuer: sender,
            flags,
        },
    );
    if may_proxy != 0 {
        l.emit(
            Audience::Public,
            Event::ProxiesSet {
                token: id,
                proxies: 0,
                may_proxy,
            },
        );
    }
    open_balance(l, id, sender, sender, flags);
    Ok(id)
}

/// A PROXIED TOKEN PROMISES ONLY ITS INTERFACE. Rules about taking and
/// freezing cannot be enforced by this service on a token whose issuer's
/// service runs its actions, so a token that may be proxied at all is
/// one whose issuer holds the full rights to take and to freeze (and, to
/// confirm, to cancel, and reads everything): the two exclude each other.
fn proxied_keeps_rights(flags: u8, may_proxy: u8) -> Result<()> {
    require(
        may_proxy == 0
            || (flags & token_flag::DENIED_TO_PROXIED == 0
                && flags & token_flag::ISSUER_SEES_ALL != 0),
        Error::ProxyNeedsRights,
    )
}

/// ONLY A TOKEN CREATED TO LET ITS ISSUER SEE ALL KEEPS A HISTORY FOR ITS
/// ISSUER: `KEEPS_HISTORY` needs `ISSUER_SEES_ALL`.
fn history_needs_sees_all(flags: u8) -> Result<()> {
    require(
        flags & token_flag::KEEPS_HISTORY == 0 || flags & token_flag::ISSUER_SEES_ALL != 0,
        Error::HistoryNeedsSeesAll,
    )
}

/// Whether the entries of a token with these settings are listed for its
/// issuer: it sees all AND keeps a history now.
pub(crate) const fn listed(flags: u8) -> bool {
    flags & token_flag::LISTED_FOR_ISSUER == token_flag::LISTED_FOR_ISSUER
}

/// LOGS ONE CHANGE TO A TOKEN, under a number of its own. `flags`: the
/// token's settings as they are after the change (whether it is listed
/// for the issuer too).
fn change<L: Ledger>(l: &mut L, token: Tid, what: Change, value: u64, by: Account, flags: u8) {
    let seq = l.sequence();
    l.log(
        seq,
        &Entry::Change {
            token,
            what,
            value,
            by,
        },
        listed(flags),
    );
}

/// THE CHAINS A TRANSFER IS PUT ON. For each of its two addresses whose
/// row has `terms::LINKS` (`from_linked`, `to_linked`): the pair of that
/// row's trustee and each OTHER account among the two addresses'
/// trustees and beneficiaries. Each distinct pair once: its head row is
/// read (the number of the pair's transfer before this one), rewritten
/// with this transfer's number, and the link goes into the log entry.
/// WHERE NEITHER ROW HAS THE BIT NOTHING IS READ AND NOTHING WRITTEN.
fn link<L: Ledger>(
    l: &mut L,
    seq: Seq,
    from: &Addr,
    from_linked: bool,
    to: &Addr,
    to_linked: bool,
) -> Vec<log::Link> {
    if !from_linked && !to_linked {
        return Vec::new();
    }
    let all = dedup(vec![
        from.trustee,
        from.beneficiary,
        to.trustee,
        to.beneficiary,
    ]);
    let mut pairs: Vec<(Account, Account)> = Vec::new();
    for (linked, trustee) in [(from_linked, from.trustee), (to_linked, to.trustee)] {
        if linked {
            for other in all.iter().filter(|other| **other != trustee) {
                pairs.push(log::pair(trustee, *other));
            }
        }
    }
    pairs.sort_unstable();
    pairs.dedup();
    pairs
        .into_iter()
        .map(|(a, b)| {
            let prev = l.pair_head(a, b).unwrap_or(0);
            l.set_pair_head(a, b, Some(seq));
            log::Link { a, b, prev }
        })
        .collect()
}

// ---- moving funds: the rule ----

/// Where the funds of a transfer come from.
enum Source {
    /// The token's unissued amount: a mint.
    Unissued,
    /// The row in this slot.
    Row(usize),
}

/// Where the funds of a transfer come to rest.
enum Dest {
    /// The token's retired amount: a burn.
    Retired,
    /// The row in this slot, at this address (the temporary escrow if the
    /// transfer waits), opened with these terms if it is not there yet.
    Row(usize, Addr, u8),
}

/// THE RULE, FIRST HALF: may `amount` LEAVE `from` by `sender`'s act.
///
/// - Unissued: only its trustee, who must be the token's issuer, and no
///   more than authorized less issued. Retired: nobody, the issuer
///   included.
/// - Any other address: the sender is its trustee and the row has
///   `TRUSTEE_WITHDRAWS`, or its beneficiary and the row has
///   `BENEFICIARY_WITHDRAWS`; the row is not `FROZEN`; and the amount is
///   all of it if the row is `ALL_OR_NOTHING` (which constrains what
///   leaves, never what arrives).
/// - Or the sender has the issuer's right (`Work::right`), which none of
///   those three binds. A stranger without it is refused before the row
///   is read.
fn leave<L: Ledger>(
    w: &mut Work<L>,
    sender: Account,
    from: &Addr,
    amount: Amount,
) -> Result<Source> {
    if from.is_of_token() {
        let t = w.tok()?;
        require(from.kind == kind::UNISSUED, Error::MayNotWithdraw)?;
        require(
            t.issuer == sender && from.trustee == sender,
            Error::NotOwner,
        )?;
        require(
            t.max_issued.saturating_sub(w.totals().issued) >= amount,
            Error::SupplyExceeded,
        )?;
        return Ok(Source::Unissued);
    }
    let party = from.has(sender);
    if !party {
        require(w.right(sender), Error::Unauthorized)?;
    }
    let i = w.slot(from);
    let row = slot_at(&mut w.rows, i).now.ok_or(Error::Insufficient)?;
    let frozen = row.orders & orders::FROZEN != 0;
    let may = (sender == from.trustee && row.terms & terms::TRUSTEE_WITHDRAWS != 0)
        || (sender == from.beneficiary && row.terms & terms::BENEFICIARY_WITHDRAWS != 0);
    let part = amount < row.amount && row.terms & terms::ALL_OR_NOTHING != 0;
    let frozen = frozen && w.freeze_binds(sender);
    if (frozen || !may || part) && !w.right(sender) {
        require(!frozen, Error::Frozen)?;
        require(may, Error::MayNotWithdraw)?;
        return Err(Error::WholeOnly);
    }
    require(row.amount >= amount, Error::Insufficient)?;
    Ok(Source::Row(i))
}

/// THE RULE, SECOND HALF: what happens when the funds ARRIVE at `to`.
/// `Ok` is where they come to rest (they land, or they wait in a
/// temporary escrow); `Err` is the transfer refused. The table is in
/// `ONE-TRANSFER-DESIGN.md`, section (b); each arm below is one line of it.
///
/// A TRANSFER THAT WAITS is kept at `{sender, receiver, WAITING, seq}`:
/// the tag of its temporary escrow is the transfer's own number, so two
/// transfers alike in everything wait as two rows.
fn arrive<L: Ledger>(
    w: &mut Work<L>,
    sender: Account,
    from: &Addr,
    to: &Addr,
    flags: u8,
    expect: u8,
    seq: Seq,
) -> Result<Dest> {
    if let Some(dest) = arrive_at(w, sender, from, to, flags & flag::WAIT != 0, expect)? {
        return Ok(dest);
    }
    // It waits: the sender holds it for the receiver, in a temporary
    // escrow of its own.
    // (A new number has no row: nothing is there to be frozen.)
    let waiting = Addr::tagged(sender, to.trustee, kind::WAITING, seq);
    let j = w.slot(&waiting);
    Ok(Dest::Row(j, waiting, terms::WAITING))
}

/// WHAT `canReceive` ANSWERS.
pub mod receive {
    /// The transfer would be refused on arriving (or the question is
    /// malformed, or the token does not exist or is cancelled).
    pub const FAILS: u8 = 0;
    /// The funds would be at `to` at once.
    pub const LANDS: u8 = 1;
    /// The funds would wait in a temporary escrow under the sender until
    /// the receiver takes them.
    pub const WAITS: u8 = 2;
}

/// WHAT A TRANSFER FROM `from` TO `to` WOULD DO ON ARRIVING, as sent by
/// the trustee of `from`: land, wait or fail ([`receive`]). The second
/// half of the rule and nothing of the first: it says nothing of whether
/// the funds may leave `from`. Reads; changes nothing; never refuses.
/// The built-in rule's answer: a token that routes transfers to its
/// issuer's service is not asked.
pub fn can_receive<L: Ledger>(l: &mut L, token: Tid, from: &Addr, to: &Addr) -> u8 {
    let shape = check_addr(from).is_ok()
        && check_addr(to).is_ok()
        && from != to
        && !to.is_pending()
        && to.kind != kind::UNISSUED;
    let Some(record) = get_token(l, token).ok().filter(|_| shape) else {
        return receive::FAILS;
    };
    let mut w = Work::new(l, token, Some(record));
    match arrive_at(&mut w, from.trustee, from, to, false, 0) {
        Ok(Some(_)) => receive::LANDS,
        Ok(None) => receive::WAITS,
        Err(_) => receive::FAILS,
    }
}

/// The decision of [`arrive`]: `Some` where the funds land, `None` where
/// they wait at an account's balance. Reads only.
fn arrive_at<L: Ledger>(
    w: &mut Work<L>,
    sender: Account,
    from: &Addr,
    to: &Addr,
    wait: bool,
    expect: u8,
) -> Result<Option<Dest>> {
    if to.kind == kind::RETIRED {
        // Retired: lands, from anyone who could take the funds. The
        // address must name the issuer.
        require(!wait, Error::NoAckHere)?;
        let t = w.tok()?;
        require(to.trustee == t.issuer, Error::BadAddress)?;
        return Ok(Some(Dest::Retired));
    }
    let i = w.slot(to);
    let row = slot_at(&mut w.rows, i).now;
    // A frozen address takes nothing in, from anybody but the issuer:
    // refused, never left waiting.
    if row.is_some_and(|r| r.orders & orders::FROZEN != 0) {
        require(!w.freeze_binds(sender), Error::Frozen)?;
    }
    if to.is_own() {
        let account = to.trustee;
        // The account's own act (this is how a transfer that waits is
        // accepted), or funds going back to the account that held them
        // as trustee (cancelled, sent back, released): nothing to ask.
        if sender == account || (from.trustee == account && !from.is_of_token()) {
            // AN ACCOUNT HOLDS A TOKEN ONLY IF IT ACCEPTED IT: its balance
            // row is there. A claim does not accept by itself.
            require(row.is_some(), Error::NotAccepted)?;
            return Ok(Some(Dest::Row(i, *to, terms::OWN)));
        }
        require(
            row.is_some() || w.l.account_exists(account),
            Error::NoSuchAccount,
        )?;
        let arrival = row.map_or(0, |r| r.terms);
        require(arrival & terms::REFUSES == 0, Error::Rejected)?;
        if arrival & terms::ANYONE_DEPOSITS != 0 && !wait {
            return Ok(Some(Dest::Row(i, *to, terms::OWN)));
        }
        return Ok(None);
    }
    // An escrow cannot acknowledge by hand, and nothing waits forever.
    require(!wait, Error::NoAckHere)?;
    let opens_with = match row {
        Some(row) => row.terms,
        None => {
            if sender != to.beneficiary {
                require(w.known(to.beneficiary), Error::NoSuchAccount)?;
            }
            // ONLY THE TRUSTEE CREATES AN ESCROW IN ITS NAMESPACE. A row
            // that somebody else's deposit opens rests on the trustee's
            // prior act: its standing offer for the kind.
            match w.l.offer(to.trustee, w.token, to.kind) {
                // Opened under the trustee's offer, on the trustee's
                // terms, never the depositor's (and never, by the trustee
                // itself, on terms its public offer denies: stated terms
                // must be the offer's, which the check below holds).
                Some(offered) => offered,
                // No offer: only its trustee opens it, by its own act;
                // and a trustee holds only a token it has accepted. (A
                // trustee with an offer accepted before it could offer.)
                // IT OPENS ON THE TERMS THE TRUSTEE'S TRANSFER STATES
                // (owner, #2410: one transfer opens an escrow on chosen
                // terms), which must be terms an escrow can have; with
                // none stated, either party takes from it.
                None => {
                    require(sender == to.trustee, Error::NotOpen)?;
                    require(w.row(&Addr::own(to.trustee)).is_some(), Error::NotAccepted)?;
                    if expect != 0 {
                        check_terms(expect)?;
                        expect
                    } else {
                        terms::DEFAULT
                    }
                }
            }
        }
    };
    // THE TERMS THE SENDER EXPECTS OF THE DESTINATION, where it states
    // them: the row's own, or those it opens with. ONE READING FOR
    // EVERYBODY: "the terms this transfer expects the destination to
    // have, creating it so if the sender is the one who creates it".
    if expect != 0 {
        require(opens_with == expect, Error::TermsDiffer)?;
    }
    // The trustee and the beneficiary always deposit. Anybody else only
    // where the third-party bit says so, or by the issuer's right.
    if !to.has(sender) {
        if opens_with & terms::ANYONE_DEPOSITS != 0 {
            // Nobody is given something they could withdraw of a token
            // they reject; what cannot be withdrawn (fuel) cannot be
            // refused.
            if claimable(opens_with) {
                let theirs = w.row(&Addr::own(to.beneficiary));
                require(
                    theirs.map_or(0, |r| r.terms) & terms::REFUSES == 0,
                    Error::Rejected,
                )?;
            }
        } else {
            require(w.right(sender), Error::NoDeposits)?;
        }
    }
    Ok(Some(Dest::Row(i, *to, opens_with)))
}

/// THE RULE. Every movement of funds is this function and nothing else.
///
/// THE FLAGS (`flag`): `PROVE` asks for a merkle event of this transfer;
/// `WAIT` asks for the receiver's acknowledgement. A transfer changes no
/// row's orders.
///
/// THE MERKLE EVENT is emitted when any of three bits is set: the
/// transfer's own `PROVE`; `TRUSTEE_PROVES` on the row the funds LEAVE;
/// `BENEFICIARY_PROVES` on that row. (The two standing orders are set
/// and cleared by `set_order` alone.)
///
/// `expect`: the terms the sender expects of the escrow it pays into; 0
/// states nothing.
///
/// `from`: `None` is the sender's own balance. `to`: `None` is the
/// token's retired address (a burn), named once the record is read.
#[allow(clippy::too_many_arguments)]
fn transfer<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    from: Option<&Addr>,
    to: Option<&Addr>,
    amount: Amount,
    memo: &str,
    data: &[u8],
    flags: u8,
    expect: u8,
    mode: Mode,
) -> Result<Done> {
    // The shape of the call, which reads nothing: the same for every
    // token, proxied or not.
    require(amount > 0, Error::ZeroAmount)?;
    check_memo(memo)?;
    require(data.len() <= MAX_DATA, Error::DataTooLong)?;
    require(data.is_empty() || l.data_ok(data), Error::BadData)?;
    require(flags & !flag::ALL == 0, Error::BadFlags)?;
    let own = Addr::own(sender);
    let from = from.unwrap_or(&own);
    check_addr(from)?;
    if let Some(to) = to {
        check_addr(to)?;
        require(from != to, Error::SameAddress)?;
        // A transfer that waits is made by a transfer; nobody deposits
        // into one. And nothing is put back into unissued.
        require(
            !to.is_pending() && to.kind != kind::UNISSUED,
            Error::ReservedType,
        )?;
    }

    // EVERY TRANSFER READS THE TOKEN'S RECORD, once, first (owner): its
    // issuer, its settings and what it proxies are what the rest is
    // judged by.
    let record = get_token(l, token)?;
    let retired = Addr::retired(record.issuer);
    let to = to.unwrap_or(&retired);
    let asked = gate(l, &record, sender, proxy::TRANSFER, mode, || {
        Ask::Transfer {
            sender,
            from: *from,
            to: *to,
            amount,
            memo: memo.into(),
            data: data.into(),
            flags,
            terms: expect,
        }
    })?;
    match asked {
        // (THE ISSUER'S SERVICE DID IT: nothing moved here, and the
        // transfer takes no number.)
        Some(Reply::Handled(_) | Reply::Answered(_)) => return Ok(Done::Nothing),
        // FROM THE FIRST READ: the issuer may have changed anything.
        // (The addresses are carried: an issuer is for good.)
        Some(Reply::Continue) => {
            return transfer(
                l,
                sender,
                token,
                Some(from),
                Some(to),
                amount,
                memo,
                data,
                flags,
                expect,
                Mode::Plain,
            )
        }
        None => {}
    }
    // THE TRANSFER'S NUMBER: one, taken once the built-in is known to
    // run and before any row is read.
    let seq = l.sequence();
    let mut w = Work::new(l, token, Some(record));
    let source = leave(&mut w, sender, from, amount)?;
    let dest = arrive(&mut w, sender, from, to, flags, expect, seq)?;

    // ---- move them ----
    // (`linked`: whether the row at each end has `terms::LINKS`.)
    let (from_terms, from_orders, from_linked) = match source {
        Source::Unissued => {
            let mut totals = w.totals();
            totals.issued += amount; // (`leave` checked it against max_issued)
            w.set_totals(totals);
            (0, 0, false)
        }
        Source::Row(i) => {
            let row = slot_at(&mut w.rows, i)
                .now
                .as_mut()
                .ok_or(Error::Insufficient)?;
            row.amount -= amount; // (`leave` checked it)
            (
                if from.is_own() { 0 } else { row.terms },
                row.orders,
                row.terms & terms::LINKS != 0,
            )
        }
    };
    let (now_at, to_terms, to_linked) = match dest {
        Dest::Retired => {
            let mut totals = w.totals();
            totals.retired = totals.retired.checked_add(amount).ok_or(Error::Overflow)?;
            w.set_totals(totals);
            (*to, 0, false)
        }
        Dest::Row(i, at, opens_with) => {
            let row = slot_at(&mut w.rows, i).now.get_or_insert(Row {
                amount: 0,
                terms: opens_with,
                orders: 0,
            });
            row.amount = row.amount.checked_add(amount).ok_or(Error::Overflow)?;
            (
                at,
                if at.is_own() { 0 } else { row.terms },
                row.terms & terms::LINKS != 0,
            )
        }
    };
    let supply = if w.totals_changed { w.totals } else { None };
    let holders = w.finish();
    count(l, &record, from, &now_at, amount, holders, seq);
    let links = link(l, seq, from, from_linked, &now_at, to_linked);
    // THE LOG ENTRY, under the transfer's number: the one row that keeps
    // the memo and the data.
    l.log(
        seq,
        &Entry::Transfer {
            token,
            from: *from,
            to: now_at,
            amount,
            flags,
            by: sender,
            memo: memo.into(),
            data: data.into(),
            links,
        },
        listed(record.flags),
    );
    // For the accounts of the two addresses; and for the issuer of a
    // token that was created letting its issuer see all.
    let seen = Addr::own(record.issuer);
    let audience = if record.flags & token_flag::ISSUER_SEES_ALL != 0 {
        readers(&[from, &now_at, &seen])
    } else {
        readers(&[from, &now_at])
    };
    l.emit(
        audience,
        Event::Transferred {
            token,
            seq,
            from: *from,
            from_terms,
            to: now_at,
            to_terms,
            amount,
            flags,
            memo: memo.into(),
            data: data.into(),
            by: sender,
        },
    );
    if let Some(totals) = supply {
        emit_supply(l, token, &totals);
    }
    if flags & flag::PROVE != 0 || from_orders & orders::PROVES != 0 {
        l.prove(token, from, &now_at, amount, memo, data);
    }
    Ok(Done::Transfer(seq))
}

// ---- what is not a transfer: an address's settings ----

/// ACCEPTING A TOKEN. The balance row is the record: opened here, at
/// zero, and never removed. Accepting again is nothing. (The token row
/// is read: no row is made for a token that does not exist.)
///
/// THE ISSUER'S SAY. Unless the token is open to all (`proxy::ACCEPT`
/// is not in its `may_proxy`): an account the issuer rejected in advance
/// is refused; one it approved is accepted; and with nothing recorded
/// for it, where the token proxies `ACCEPT` now, the issuer's service is
/// asked ([`Ledger::ask`] with `Ask::Accept`) and aborts, lets the
/// built-in go on, or handles it (no row is then opened here). With
/// nothing recorded and `ACCEPT` not proxied now, the account is
/// accepted. THE ROW IS WRITTEN AFTER THE CALL RETURNS: whatever the
/// issuer's service does while it is asked, the account holds nothing
/// yet.
fn accept<L: Ledger>(l: &mut L, sender: Account, token: Tid, mode: Mode) -> Result<Done> {
    let t = get_token(l, token)?;
    if l.row(token, &Addr::own(sender)).is_some() {
        return Ok(Done::Nothing);
    }
    // THE ISSUER'S SAY, while it has not given it up (`ACCEPT` in what
    // the token may proxy): what it recorded in advance binds; with
    // nothing recorded and `ACCEPT` proxied now, its service is asked.
    if t.may_proxy & proxy::ACCEPT != 0 {
        match l.holder(token, sender) {
            Some(Holder::Rejected) => return Err(Error::HolderRejected),
            Some(Holder::Approved) => {}
            None => match gate(l, &t, sender, proxy::ACCEPT, mode, || Ask::Accept {
                account: sender,
            })? {
                // (The issuer keeps its own record of who holds.)
                Some(Reply::Handled(_) | Reply::Answered(_)) => return Ok(Done::Nothing),
                // From the first read: the issuer may have recorded
                // something for the account while it was asked.
                Some(Reply::Continue) => return accept(l, sender, token, Mode::Plain),
                None => {}
            },
        }
    }
    open_balance(l, token, sender, t.issuer, t.flags);
    Ok(Done::Nothing)
}

/// Opens the balance of an account that accepts a token (which its
/// issuer does by creating it), and says so: to the account, and to the
/// issuer where it sees all that happens in its token. Such a token's
/// holders are also listed for the issuer's queries.
fn open_balance<L: Ledger>(l: &mut L, token: Tid, account: Account, issuer: Account, flags: u8) {
    l.set_row(token, &Addr::own(account), Some(&Row::own()), false);
    let seen = flags & token_flag::ISSUER_SEES_ALL != 0;
    if seen {
        l.list_holder(token, account);
    }
    let told = if seen || account == issuer { issuer } else { 0 };
    let readers = if told != 0 && told != account {
        vec![account, told]
    } else {
        vec![account]
    };
    l.emit(
        Audience::of(&dedup(readers)),
        Event::Accepted {
            token,
            account,
            issuer: told,
        },
    );
}

fn dedup(mut accounts: Vec<Account>) -> Vec<Account> {
    accounts.sort_unstable();
    accounts.dedup();
    accounts
}

/// THE ISSUER'S SAY, IN ADVANCE. Only the issuer; refused (for a record
/// to be made) once the token is open to all, when it would bind
/// nobody. Taking a record away is never refused: that is how the
/// records of a token that became open to all are cleared. It does
/// nothing to what an account already holds: a rejected account that
/// accepted before keeps its balance and goes on using it (the issuer's
/// tool there is the freeze, where it kept it).
fn set_holder<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    account: Account,
    holder: Option<Holder>,
) -> Result<Done> {
    let t = get_token(l, token)?;
    require_owner(&t, sender)?;
    if holder.is_some() {
        require(t.may_proxy & proxy::ACCEPT != 0, Error::OpenToAll)?;
    }
    let was = l.holder(token, account);
    if was != holder {
        if was.is_none() {
            require(l.account_exists(account), Error::NoSuchAccount)?;
        }
        l.set_holder(token, account, holder);
        l.emit(
            Audience::of(&dedup(vec![account, sender])),
            Event::HolderSet {
                token,
                account,
                issuer: sender,
                holder: Holder::to_u8(holder),
            },
        );
    }
    Ok(Done::Nothing)
}

fn set_state<L: Ledger>(l: &mut L, sender: Account, token: Tid, state: State) -> Result<Done> {
    let own = Addr::own(sender);
    // (Read for one thing: a cancelled token takes no action.)
    let t = get_token(l, token)?;
    let mut w = Work::new(l, token, Some(t));
    // (An account that has not accepted the token has no balance to
    // set: what is sent to it is held under its sender.)
    let mut row = w.row(&own).ok_or(Error::NotAccepted)?;
    if State::of(row.terms) != state {
        row.terms = row.terms & !terms::ARRIVAL | state.bits();
        let i = w.slot(&own);
        slot_at(&mut w.rows, i).now = Some(row);
        w.finish();
        l.emit(
            Audience::of(&[sender]),
            Event::StateSet {
                account: sender,
                token,
                state,
            },
        );
    }
    Ok(Done::Nothing)
}

fn set_offer<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    kind_: u8,
    offered: Option<u8>,
    mode: Mode,
) -> Result<Done> {
    let t = get_token(l, token)?;
    match gate(l, &t, sender, proxy::SET_UP, mode, || Ask::SetOffer {
        sender,
        kind: kind_,
        terms: offered,
    })? {
        Some(Reply::Handled(_) | Reply::Answered(_)) => return Ok(Done::Nothing),
        Some(Reply::Continue) => return set_offer(l, sender, token, kind_, offered, Mode::Plain),
        None => {}
    }
    require(
        kind_ == kind::NONE || kind_ >= kind::FIRST_FREE,
        Error::ReservedType,
    )?;
    if let Some(offered) = offered {
        check_terms(offered)?;
        // A trustee holds only a token it has accepted.
        require(
            l.row(token, &Addr::own(sender)).is_some(),
            Error::NotAccepted,
        )?;
    }
    if l.offer(sender, token, kind_) != offered {
        l.set_offer(sender, token, kind_, offered);
        l.emit(
            Audience::Public,
            Event::OfferSet {
                trustee: sender,
                token,
                kind: kind_,
                terms: offered,
            },
        );
    }
    Ok(Done::Nothing)
}

/// What a trustee may offer, or open an escrow with.
fn check_terms(offered: u8) -> Result<()> {
    require(offered & !terms::OFFERABLE == 0, Error::BadSettings)?;
    // Funds nobody could take out would be retired funds the token's
    // totals do not count: only the retired address has neither bit.
    require(offered & terms::DEFAULT != 0, Error::BadSettings)
}

/// THE STANDING ORDERS are set and cleared here and nowhere else: a
/// party of an address sets or clears ITS OWN bit on that row (the
/// trustee `TRUSTEE_PROVES`, the beneficiary `BENEFICIARY_PROVES`; an
/// account that is both, both), without moving funds. Anybody else is
/// refused, the issuer too: it has no bit, and uses `PROVE` on its own
/// transfers. It never changes an amount or the freeze bit. On a row
/// that exists: two gets (the token's record, which every action reads
/// first, and the row), one put. Opening a row reads more (the
/// trustee's own balance, the offer).
///
/// SETTING UP AN ESCROW BEFORE IT IS FUNDED. Where the address has no
/// row, setting the order opens one, empty, with the sender's bit (the
/// order keeps it at zero; clearing the order removes it again unless
/// its terms keep it). ONLY THE TRUSTEE CREATES AN ESCROW IN ITS
/// NAMESPACE: for an address whose trustee is not its beneficiary the
/// sender must be the trustee, and the row opens with `given` terms,
/// else with the terms the trustee offers for that kind, else with
/// `terms::DEFAULT`. A beneficiary is refused there. An account opens
/// its own balance. The temporary escrow of a transfer that waits is
/// made only by that transfer.
///
/// On a row that exists `given` must be absent or the row's own terms:
/// terms are fixed at opening.
fn set_order<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    addr: &Addr,
    on: bool,
    given: Option<u8>,
    mode: Mode,
) -> Result<Done> {
    check_addr(addr)?;
    require(!addr.is_of_token(), Error::BadAddress)?;
    let t = get_token(l, token)?;
    match gate(l, &t, sender, proxy::SET_UP, mode, || Ask::SetOrder {
        sender,
        addr: *addr,
        on,
        terms: given,
    })? {
        Some(Reply::Handled(_) | Reply::Answered(_)) => return Ok(Done::Nothing),
        Some(Reply::Continue) => return set_order(l, sender, token, addr, on, given, Mode::Plain),
        None => {}
    }
    require(addr.has(sender), Error::Unauthorized)?;
    let mine = if addr.trustee == sender {
        orders::TRUSTEE_PROVES
    } else {
        0
    } | if addr.beneficiary == sender {
        orders::BENEFICIARY_PROVES
    } else {
        0
    };
    let mut w = Work::new(l, token, Some(t));
    let i = w.slot(addr);
    let mut row = match slot_at(&mut w.rows, i).now {
        Some(row) => {
            require(
                given.is_none_or(|given| given == row.terms),
                Error::BadSettings,
            )?;
            row
        }
        // Clearing where there is no row is nothing: unless the trustee
        // states terms, which OPENS THE ROW EMPTY WITH NO ORDER ON IT
        // (below).
        None if !on && !(given.is_some() && sender == addr.trustee) => return Ok(Done::Nothing),
        None => {
            require(!addr.is_pending(), Error::ReservedType)?;
            // (An own balance is opened by accepting the token, and by
            // nothing else.)
            require(!addr.is_own(), Error::NotAccepted)?;
            let opens_with = {
                require(sender == addr.trustee, Error::NotOpen)?;
                // A trustee holds only a token it has accepted.
                require(w.row(&Addr::own(sender)).is_some(), Error::NotAccepted)?;
                require(w.known(addr.beneficiary), Error::NoSuchAccount)?;
                // WHERE THE TRUSTEE OFFERS THIS KIND, THE ROW OPENS ON THE
                // OFFER'S TERMS AND NO OTHER: a depositor relies on the
                // public offer, and the row's terms govern from then on.
                // A trustee that wants other terms uses another kind, or
                // changes its public offer first.
                match (w.l.offer(addr.trustee, token, addr.kind), given) {
                    (Some(offered), given) => {
                        require(
                            given.is_none_or(|given| given == offered),
                            Error::BadSettings,
                        )?;
                        offered
                    }
                    (None, Some(given)) => {
                        check_terms(given)?;
                        given
                    }
                    (None, None) => terms::DEFAULT,
                }
            };
            Row {
                amount: 0,
                terms: opens_with,
                orders: 0,
            }
        }
    };
    let orders = if on {
        row.orders | mine
    } else {
        row.orders & !mine
    };
    // OPENED EMPTY, WITH NO ORDER (`on` false, terms stated, by the
    // trustee, no row before): the row is written as it is, and it must be
    // one that stays when it is empty, or nothing would be stored.
    let opened_empty = !on && slot_at(&mut w.rows, i).now.is_none();
    if opened_empty {
        require(row.terms & terms::KEEP_ZERO != 0, Error::EmptyNeedsKeepZero)?;
    }
    if orders != row.orders || opened_empty {
        row.orders = orders;
        slot_at(&mut w.rows, i).now = Some(row);
        w.finish();
        l.emit(
            readers(&[addr]),
            Event::OrdersSet {
                token,
                addr: *addr,
                terms: if addr.is_own() { 0 } else { row.terms },
                orders,
            },
        );
    }
    Ok(Done::Nothing)
}

/// THE FREEZE BIT is the issuer's: only the token's issuer sets and
/// clears it. Setting it is refused once the token is `UNFREEZABLE`;
/// clearing never is. Only a row that exists is frozen: an escrow that
/// is not open has no terms, and an account that has not accepted the
/// token has no balance and can be paid nothing.
fn freeze<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    addr: &Addr,
    frozen: bool,
) -> Result<Done> {
    let t = get_token(l, token)?;
    require_owner(&t, sender)?;
    check_addr(addr)?;
    require(!addr.is_of_token(), Error::BadAddress)?;
    require(
        !frozen || t.flags & token_flag::UNFREEZABLE == 0,
        Error::Unfreezable,
    )?;
    let mut w = Work::new(l, token, Some(t));
    let i = w.slot(addr);
    let mut row = match slot_at(&mut w.rows, i).now {
        Some(row) => row,
        None if !frozen => return Ok(Done::Nothing),
        // Nothing is frozen where there is no row: an escrow that is not
        // open has no terms, and a balance that is not there is that of
        // an account that has not accepted the token, where nothing can
        // land.
        None => {
            return Err(if addr.is_own() {
                Error::NotAccepted
            } else {
                Error::NotOpen
            })
        }
    };
    if (row.orders & orders::FROZEN != 0) != frozen {
        row.orders = if frozen {
            row.orders | orders::FROZEN
        } else {
            row.orders & !orders::FROZEN
        };
        slot_at(&mut w.rows, i).now = Some(row);
        w.finish();
        l.emit(
            readers(&[addr]),
            Event::OrdersSet {
                token,
                addr: *addr,
                terms: if addr.is_own() { 0 } else { row.terms },
                orders: row.orders,
            },
        );
    }
    Ok(Done::Nothing)
}

// ---- a token's settings ----

/// THE SETTINGS AN ISSUER TURNS ON are the rights it gives up
/// (`token_flag::ONE_WAY`), named by their bit values, one or several in
/// one call. Each is for good: no action clears a bit. Refused: no bit, or
/// a bit that is no setting; the setting that is fixed at creation; and
/// any of them while the token may still proxy anything (a proxied token
/// promises none of these: the issuer gives up every proxy right first).
/// The record is written, and `TokenFlagsSet` emitted, only where the
/// byte changed.
fn set_token_conf<L: Ledger>(l: &mut L, sender: Account, token: Tid, setting: u8) -> Result<Done> {
    let mut t = get_token(l, token)?;
    require_owner(&t, sender)?;
    require(
        setting != 0 && setting & !token_flag::ALL == 0,
        Error::BadFlag,
    )?;
    // Given when the token was created, or never; and never taken off.
    require(
        setting & token_flag::AT_CREATION == 0,
        Error::FixedAtCreation,
    )?;
    // (Not a right given up: it goes on and off, with `SetHistory`.)
    require(
        setting & token_flag::KEEPS_HISTORY == 0,
        Error::HistoryBySetHistory,
    )?;
    // A token that may still be proxied keeps its issuer's rights: the
    // issuer first gives up every proxy right, then these.
    require(t.may_proxy == 0, Error::GiveUpProxyFirst)?;
    let flags = t.flags | setting;
    if flags != t.flags {
        t.flags = flags;
        l.set_token(&t);
        change(l, token, Change::Settings, u64::from(flags), sender, flags);
        l.emit(Audience::Public, Event::TokenFlagsSet { token, flags });
    }
    Ok(Done::Nothing)
}

/// THE ISSUER'S LIST OF EVERY TRANSFER OF ITS TOKEN, on or off: the
/// issuer only; a live token; one created to let its issuer see all.
/// While the token is proxied or not: it gives no right up. Where it
/// changed, the record is written, `TokenFlagsSet` is emitted and the
/// change is logged (listed for the issuer when it is turned ON, and
/// when it is turned off the entry that says so is the last one listed);
/// where it did not, nothing.
fn set_history<L: Ledger>(l: &mut L, sender: Account, token: Tid, on: bool) -> Result<Done> {
    let mut t = get_token(l, token)?;
    require_owner(&t, sender)?;
    require(
        t.flags & token_flag::ISSUER_SEES_ALL != 0,
        Error::HistoryNeedsSeesAll,
    )?;
    let flags = if on {
        t.flags | token_flag::KEEPS_HISTORY
    } else {
        t.flags & !token_flag::KEEPS_HISTORY
    };
    if flags != t.flags {
        let was = t.flags;
        t.flags = flags;
        l.set_token(&t);
        let what = if on {
            Change::HistoryOn
        } else {
            Change::HistoryOff
        };
        // (Listed for the issuer either way: `was | flags` has the bit.)
        change(l, token, what, 0, sender, was | flags);
        l.emit(Audience::Public, Event::TokenFlagsSet { token, flags });
    }
    Ok(Done::Nothing)
}

/// THE ICON is the issuer's: only the token's issuer sets, replaces and
/// removes it, at any time while the token is live. What is kept is the
/// handle alone, in a row of its own that no transfer reads. THE FILE IS
/// IN THE CONTENT STORE WHEN THE ICON IS SET, AND IS SMALL: the store is
/// asked for the file's size (`Ledger::file_size`), and a file it does
/// not have, or one of more than `MAX_ICON_BYTES`, is refused. What kind
/// of image the bytes are is not known here (whoever stores it checks
/// that), and the file may be taken out of the store later: a reader
/// that finds no image shows none.
fn set_icon<L: Ledger>(l: &mut L, sender: Account, token: Tid, handle: &Handle) -> Result<Done> {
    require(crate::is_content_id(handle), Error::NotContentId)?;
    let t = get_token(l, token)?;
    require_owner(&t, sender)?;
    if l.icon(token) != Some(*handle) {
        let size = l.file_size(handle).ok_or(Error::IconNotStored)?;
        require(size <= crate::MAX_ICON_BYTES, Error::IconTooLarge)?;
        l.set_icon(token, Some(*handle));
        change(l, token, Change::IconSet, 0, sender, t.flags);
        l.emit(
            Audience::Public,
            Event::IconSet {
                token,
                handle: *handle,
            },
        );
    }
    Ok(Done::Nothing)
}

fn remove_icon<L: Ledger>(l: &mut L, sender: Account, token: Tid) -> Result<Done> {
    let t = get_token(l, token)?;
    require_owner(&t, sender)?;
    require(l.icon(token).is_some(), Error::NoIcon)?;
    l.set_icon(token, None);
    change(l, token, Change::IconRemoved, 0, sender, t.flags);
    l.emit(Audience::Public, Event::IconRemoved { token });
    Ok(Done::Nothing)
}

/// WHAT THE TOKEN IS, IN ITS ISSUER'S WORDS (gofractally/psibase#2987).
/// The three texts are the issuer's alone to give, while the token is
/// live, and are held to their bounds and to being one line each BEFORE
/// anything is read. They are kept in a row of their own: this action,
/// sweeping the token's record and queries read it, and no transfer.
/// THE EVENT NAMES THE TOKEN ONLY: whoever shows the token reads the
/// words, so the public stream carries none of an issuer's text.
fn describe<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    display_name: &str,
    description: &str,
    rim: &str,
) -> Result<Done> {
    require(
        display_name.len() <= MAX_DISPLAY_NAME,
        Error::DisplayNameTooLong,
    )?;
    // (The bytes first: they bound the walk that counts characters.)
    require(
        description.len() <= MAX_DESCRIPTION
            && description.chars().count() <= MAX_DESCRIPTION_CHARS,
        Error::DescriptionTooLong,
    )?;
    require(rim.len() <= MAX_RIM, Error::RimTooLong)?;
    require(
        crate::one_line(display_name) && crate::one_line(description) && crate::one_line(rim),
        Error::NotOneLine,
    )?;
    let t = get_token(l, token)?;
    require_owner(&t, sender)?;
    let words = Words {
        display_name: display_name.into(),
        description: description.into(),
        rim: rim.into(),
    };
    if l.words(token).unwrap_or_default() != words {
        l.set_words(token, (!words.is_empty()).then_some(&words));
        change(l, token, Change::Described, 0, sender, t.flags);
        l.emit(Audience::Public, Event::Described { token });
    }
    Ok(Done::Nothing)
}

/// AN ACCOUNT'S MARK is its own: the row is keyed by the sender, so
/// nobody sets another's. THE FILE IS IN THE CONTENT STORE WHEN THE MARK
/// IS SET, AND IS SMALL, exactly as an icon's (`set_icon`). No token is
/// read: an account that issues nothing may have a mark, which nothing
/// shows.
fn set_mark<L: Ledger>(l: &mut L, sender: Account, handle: &Handle) -> Result<Done> {
    require(crate::is_content_id(handle), Error::NotContentId)?;
    if l.mark(sender) != Some(*handle) {
        let size = l.file_size(handle).ok_or(Error::MarkNotStored)?;
        require(size <= crate::MAX_ICON_BYTES, Error::MarkTooLarge)?;
        l.set_mark(sender, Some(*handle));
        l.emit(
            Audience::Public,
            Event::MarkSet {
                issuer: sender,
                handle: *handle,
            },
        );
    }
    Ok(Done::Nothing)
}

fn remove_mark<L: Ledger>(l: &mut L, sender: Account) -> Result<Done> {
    require(l.mark(sender).is_some(), Error::NoMark)?;
    l.set_mark(sender, None);
    l.emit(Audience::Public, Event::MarkRemoved { issuer: sender });
    Ok(Done::Nothing)
}

/// A TRUSTEE'S NAME FOR A KIND OF ACCOUNT IT KEEPS. The row is keyed by
/// (sender, kind): an account names only its own kinds, and only those a
/// trustee gives a meaning to (`kind::FIRST_FREE` and up; the kinds
/// below are the token rule's and are named by whoever shows them). No
/// token is read: a kind is the trustee's across every token.
fn name_kind<L: Ledger>(l: &mut L, sender: Account, kind: u8, name: &str) -> Result<Done> {
    require(kind >= kind::FIRST_FREE, Error::KindNotFree)?;
    require(name.len() <= MAX_KIND_NAME, Error::KindNameTooLong)?;
    require(crate::one_line(name), Error::NotOneLine)?;
    if l.kind_name(sender, kind).unwrap_or_default() != name {
        l.set_kind_name(sender, kind, (!name.is_empty()).then_some(name));
        l.emit(
            Audience::Public,
            Event::KindNamed {
                trustee: sender,
                kind,
                name: name.into(),
            },
        );
    }
    Ok(Done::Nothing)
}

/// THE TWO TOKENS A TOKEN STANDS FOR: the issuer's alone to say, while
/// the token is live. Each half is a token that has a record when this
/// is said (a cancelled one too: it is still a token), is not the token
/// itself, and is not the other half. A half whose record is swept
/// later leaves the row as it is: a reader that finds no such token
/// shows that half plain. Both 0: the token stands for none.
fn set_halves<L: Ledger>(l: &mut L, sender: Account, token: Tid, a: Tid, b: Tid) -> Result<Done> {
    let t = get_token(l, token)?;
    require_owner(&t, sender)?;
    let halves = if a == 0 && b == 0 {
        None
    } else {
        require(a != token && b != token && a != b, Error::BadHalves)?;
        require(
            l.token(a).is_some() && l.token(b).is_some(),
            Error::BadHalves,
        )?;
        Some((a, b))
    };
    if l.halves(token) != halves {
        l.set_halves(token, halves);
        let value = u64::from(a) | u64::from(b) << 32;
        change(l, token, Change::HalvesSet, value, sender, t.flags);
        l.emit(Audience::Public, Event::HalvesSet { token, a, b });
    }
    Ok(Done::Nothing)
}

fn set_name<L: Ledger>(l: &mut L, sender: Account, token: Tid, name: &TokenName) -> Result<Done> {
    // A NAME IS THE EXACT CODE OF ITS TEXT: a number that is no name's
    // code is refused here, on chain, before anything is read.
    require(name.is_code(), Error::BadName)?;
    let t = get_token(l, token)?;
    require_owner(&t, sender)?;
    require(l.name(token).is_none(), Error::Named)?;
    require(l.named(sender, name).is_none(), Error::NameTaken)?;
    name_it(l, token, sender, name, t.flags);
    Ok(Done::Nothing)
}

/// Writes a token's name, logs the change and says so.
fn name_it<L: Ledger>(l: &mut L, token: Tid, issuer: Account, name: &TokenName, flags: u8) {
    l.set_name(token, issuer, name);
    change(l, token, Change::Named, name.number(), issuer, flags);
    l.emit(Audience::Public, Event::NameSet { token, name: *name });
}

// ---- issuer overrides ----

/// WHAT THE TOKEN PROXIES, and giving the right up. `proxies` is set
/// within `may_proxy`; `give_up` takes bits out of `may_proxy` for good
/// (and out of `proxies` with them). Never proxied itself: a handler
/// could otherwise make itself permanent.
fn set_proxies<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    proxies: u8,
    give_up: u8,
) -> Result<Done> {
    let mut t = get_token(l, token)?;
    require_owner(&t, sender)?;
    require((proxies | give_up) & !proxy::ALL == 0, Error::BadProxy)?;
    let was = (t.proxies, t.may_proxy);
    if give_up != 0 {
        t.may_proxy &= !give_up;
        t.proxies &= t.may_proxy;
    } else {
        require(proxies & !t.may_proxy == 0, Error::BadProxy)?;
        t.proxies = proxies;
    }
    if was != (t.proxies, t.may_proxy) {
        l.set_token(&t);
        change(
            l,
            token,
            Change::Proxies,
            u64::from(t.proxies) | u64::from(t.may_proxy) << 8,
            sender,
            t.flags,
        );
        l.emit(
            Audience::Public,
            Event::ProxiesSet {
                token,
                proxies: t.proxies,
                may_proxy: t.may_proxy,
            },
        );
    }
    Ok(Done::Nothing)
}

/// THE ISSUER'S OWN ACCOUNT OF A MOVEMENT, for a token whose transfers
/// its service runs: this service's transfer event, for that token and
/// no other, marked `flag::BY_ISSUER`, which no event of a movement this
/// service made has. No row is read or written and nothing is proven: a
/// proof is of what this service itself accounted for.
#[allow(clippy::too_many_arguments)]
fn issuer_event<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    from: &Addr,
    to: &Addr,
    amount: Amount,
    memo: &str,
    data: &[u8],
) -> Result<Done> {
    require(amount > 0, Error::ZeroAmount)?;
    check_memo(memo)?;
    require(data.len() <= MAX_DATA, Error::DataTooLong)?;
    require(data.is_empty() || l.data_ok(data), Error::BadData)?;
    check_addr(from)?;
    check_addr(to)?;
    let t = get_token(l, token)?;
    require_owner(&t, sender)?;
    require(t.proxies & proxy::TRANSFER != 0, Error::NotProxied)?;
    // ONE NUMBER, AND ONE LOG ENTRY marked as the issuer's own account.
    let seq = l.sequence();
    l.log(
        seq,
        &Entry::Transfer {
            token,
            from: *from,
            to: *to,
            amount,
            flags: flag::BY_ISSUER,
            by: sender,
            memo: memo.into(),
            data: data.into(),
            // (No row moved: nothing is linked.)
            links: Vec::new(),
        },
        listed(t.flags),
    );
    l.emit(
        readers(&[from, to, &Addr::own(t.issuer)]),
        Event::Transferred {
            token,
            seq,
            from: *from,
            from_terms: 0,
            to: *to,
            to_terms: 0,
            amount,
            flags: flag::BY_ISSUER,
            memo: memo.into(),
            data: data.into(),
            by: sender,
        },
    );
    Ok(Done::Transfer(seq))
}

/// WHAT IS AT AN ADDRESS, for whoever may know: its trustee, its
/// beneficiary, and the issuer of a token that lets its issuer see all.
/// Anybody else is refused. Where the token proxies `READ` the issuer's
/// service is asked, and may answer in the built-in's place (a token
/// whose balances are in its issuer's own tables). `base`: the issuer's
/// base read of the built-in rows, of any address of its token.
///
/// THE ANSWER IS THE ROW: its amount, its terms and its orders, so that a
/// contract can check, in the transaction, what it set up; `None` where
/// nothing is stored at the address (which is not the same as a row kept
/// at zero). The row is what was read anyway: no read more.
pub fn read<L: Ledger>(
    l: &mut L,
    asker: Account,
    token: Tid,
    addr: &Addr,
    base: bool,
) -> Result<Option<Row>> {
    read_as(
        l,
        asker,
        token,
        addr,
        if base { Mode::Base } else { Mode::Ask },
    )
}

fn read_as<L: Ledger>(
    l: &mut L,
    asker: Account,
    token: Tid,
    addr: &Addr,
    mode: Mode,
) -> Result<Option<Row>> {
    check_addr(addr)?;
    // (A cancelled token is still read. One that does not exist holds
    // nothing, and a party of the address is told so.)
    let t = l.token(token);
    if let Some(t) = &t {
        match gate(l, t, asker, proxy::READ, mode, || Ask::Read {
            asker,
            addr: *addr,
        })? {
            Some(Reply::Handled(amount)) => {
                return Ok(Some(Row {
                    amount,
                    terms: 0,
                    orders: 0,
                }))
            }
            Some(Reply::Answered(row)) => return Ok(row),
            Some(Reply::Continue) => return read_as(l, asker, token, addr, Mode::Plain),
            None => {}
        }
    } else {
        require(mode != Mode::Base, Error::TokenNotFound)?;
    }
    let sees_all = t.is_some_and(|t| {
        t.issuer == asker && (mode == Mode::Base || t.flags & token_flag::ISSUER_SEES_ALL != 0)
    });
    // A TRUSTEE'S OWN SUB-ACCOUNT ASKS AS THE TRUSTEE (its query service,
    // `trustee+1`: only an account makes its own sub-accounts). The
    // trustee's, as the owner said; a beneficiary's sub-account is nobody.
    require(
        addr.has(asker) || addr.trustee == crate::parent(asker) || sees_all,
        Error::Unauthorized,
    )?;
    Ok(crate::ledger::at(l, token, addr))
}

// ---- cancelling an issuance ----

/// CANCELLING THE ISSUANCE. The issuer's, unless it gave the right up
/// (`UNCANCELLABLE`); for good. The record keeps the time from which
/// anyone may sweep; until then only the issuer does.
fn cancel<L: Ledger>(l: &mut L, sender: Account, token: Tid, days: u8) -> Result<Done> {
    let mut t = get_token(l, token)?;
    require_owner(&t, sender)?;
    require(
        t.flags & token_flag::UNCANCELLABLE == 0,
        Error::Uncancellable,
    )?;
    require(days <= MAX_CANCEL_DAYS, Error::BadDays)?;
    // (The time is the time of the change's own number: its block's.)
    let seq = l.sequence();
    t.cancelled = log::seconds(seq)
        .saturating_add(u32::from(days) * 86_400)
        .max(1);
    l.set_token(&t);
    l.log(
        seq,
        &Entry::Change {
            token,
            what: Change::Cancelled,
            value: u64::from(t.cancelled),
            by: sender,
        },
        listed(t.flags),
    );
    l.emit(
        Audience::Public,
        Event::Cancelled {
            token,
            deadline: t.cancelled,
        },
    );
    Ok(Done::Nothing)
}

/// SWEEPING A CANCELLED TOKEN: removes the items named, at most
/// `MAX_SWEEP` of them (an action never ranges over a table: the caller
/// names what goes). By the issuer from the moment it cancelled, by
/// anyone from the record's deadline. Holders lose what they held: each
/// row removed lowers `issued` by its amount, so the token's sum still
/// holds. An item that is not there is nothing (two sweepers may race).
///
/// THE RECORD goes when no FUNDS of the token are left (`issued ==
/// retired`), with the totals and the icon. NOTHING IS STRANDED BY ITS
/// GOING: a token number that was allotted and has no record is a
/// cancelled token whose record was swept, and what is still stored
/// under it (rows that hold nothing, offers, holder records) is swept by
/// anyone. Numbers come from a counter that only grows, so none is ever
/// a token again.
fn sweep<L: Ledger>(l: &mut L, sender: Account, token: Tid, items: &[SweepItem]) -> Result<Done> {
    require(items.len() <= MAX_SWEEP, Error::TooManyRows)?;
    // (For the time: the deadline is compared with this number's block.)
    let at = l.sequence();
    let mut record = l.token(token);
    let for_issuer = record.is_some_and(|t| listed(t.flags));
    match &record {
        Some(t) => {
            require(!t.live(), Error::NotCancelled)?;
            require(
                sender == t.issuer || log::seconds(at) >= t.cancelled,
                Error::NotYet,
            )?;
        }
        None => require(
            token != 0 && token <= l.config().last_token,
            Error::TokenNotFound,
        )?,
    }
    let mut totals = record.map(|_| l.totals(token));
    let mut lowered = false;
    for item in items {
        match *item {
            SweepItem::Row(addr) => {
                check_addr(&addr)?;
                require(!addr.is_of_token(), Error::BadAddress)?;
                if let Some(row) = l.row(token, &addr) {
                    l.set_row(token, &addr, None, true);
                    if addr.is_own() {
                        l.unlist_holder(token, addr.trustee);
                    }
                    if let (Some(totals), true) = (totals.as_mut(), row.amount > 0) {
                        totals.issued = totals.issued.saturating_sub(row.amount);
                        lowered = true;
                    }
                    // A ROW THAT HELD FUNDS IS LOGGED, under a number of
                    // its own: the funds are gone. One that held nothing
                    // gets no entry.
                    if row.amount > 0 {
                        let seq = l.sequence();
                        l.log(
                            seq,
                            &Entry::Swept {
                                token,
                                addr,
                                amount: row.amount,
                                by: sender,
                            },
                            for_issuer,
                        );
                    }
                    l.emit(readers(&[&addr]), Event::Swept { token, addr });
                }
            }
            SweepItem::Offer { trustee, kind } => {
                if l.offer(trustee, token, kind).is_some() {
                    l.set_offer(trustee, token, kind, None);
                    l.emit(
                        Audience::Public,
                        Event::OfferSet {
                            trustee,
                            token,
                            kind,
                            terms: None,
                        },
                    );
                }
            }
            SweepItem::Holder(account) => {
                if l.holder(token, account).is_some() {
                    l.set_holder(token, account, None);
                    let issuer = record.map_or(0, |t| t.issuer);
                    let told = if issuer != 0 {
                        dedup(vec![account, issuer])
                    } else {
                        vec![account]
                    };
                    l.emit(
                        Audience::of(&told),
                        Event::HolderSet {
                            token,
                            account,
                            issuer,
                            holder: 0,
                        },
                    );
                }
            }
            SweepItem::Record => {
                let t = record.take().ok_or(Error::TokenNotFound)?;
                let left = totals.take().unwrap_or_default();
                require(left.issued == left.retired, Error::FundsLeft)?;
                if l.icon(token).is_some() {
                    l.set_icon(token, None);
                }
                // (And what its issuer said of it. A MARK IS THE
                // ACCOUNT'S AND A KIND'S NAME THE TRUSTEE'S, of no one
                // token: they stay.)
                if l.words(token).is_some() {
                    l.set_words(token, None);
                }
                if l.halves(token).is_some() {
                    l.set_halves(token, None);
                }
                // (ITS NAME'S ROW STAYS: a name, once given, is never
                // given again, so the issuer's later `SetName` and
                // `CreateNamed` find the name used. Nothing reads the
                // row as a token's: there is no token of this number.)
                l.remove_token(token);
                l.set_totals(token, None);
                l.unlist_issued(t.issuer, token);
                // (Its day rows go with it; and the last entry of its
                // log, listed under its issuer.)
                l.remove_days(token);
                change(l, token, Change::Removed, 0, t.issuer, t.flags);
                l.emit(Audience::Public, Event::TokenRemoved { token });
            }
        }
    }
    if let (Some(totals), true) = (&totals, lowered) {
        l.set_totals(token, Some(totals));
        emit_supply(l, token, totals);
    }
    Ok(Done::Nothing)
}
