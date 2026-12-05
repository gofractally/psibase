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
use crate::ledger::{claimable, Addr, IconType, Ledger, Row, Token};
use crate::{
    flag, kind, orders, terms, token_flag, Account, Amount, Error, Hash, Holder, Result, State, Tid, MAX_DATA,
    MAX_ICON_SIZE, MAX_MEMO, MAX_PRECISION,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// A new token, issued by the sender, for good. Gives its number.
    /// `flags`: the `token_flag` settings it starts with; the one that
    /// lets the issuer read every balance and transfer of the token
    /// (`ISSUER_SEES_ALL`) is given here or never.
    Create { precision: u8, max_issued: Amount, flags: u8 },
    /// ALIAS: a transfer from `{sender, sender, UNISSUED}` to the
    /// sender's own balance. Only the issuer is that address's trustee.
    Mint { token: Tid, amount: Amount, memo: String },
    /// ALIAS: a transfer from the sender's own balance to `{issuer,
    /// issuer, RETIRED}`.
    Burn { token: Tid, amount: Amount, memo: String },
    /// THE RULE. Moves `amount` of `token` from one address to another;
    /// `flags` are `flag` bits.
    Transfer { token: Tid, from: Addr, to: Addr, amount: Amount, memo: String, data: Vec<u8>, flags: u8 },
    /// THE RULE, WITH THE TERMS THE DEPOSITOR EXPECTS: a `Transfer` that
    /// is refused where `to` is an escrow in somebody else's namespace
    /// (its trustee is not the sender) whose terms, the row's or those it
    /// would open with, are not exactly `terms`. What a depositor was
    /// shown is then what is enforced: a trustee cannot have changed the
    /// row's terms under its public offer between the look and the
    /// deposit. To an own balance, to retired, or into an escrow the
    /// sender is the trustee of, `terms` is not looked at.
    Deposit { token: Tid, from: Addr, to: Addr, amount: Amount, memo: String, data: Vec<u8>, flags: u8, terms: u8 },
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
    SetHolder { token: Tid, account: Account, holder: Option<Holder> },
    /// Not a transfer. What happens to strangers' deposits of this token
    /// into the sender's balance from now on (held under their sender,
    /// landing, refused): the arrival bits of its own address. For an
    /// account that has accepted the token.
    SetState { token: Tid, state: State },
    /// Not a transfer. The sender, as a trustee, offers escrows of a
    /// kind in this token to anyone, on these terms; `None` withdraws the
    /// offer. Escrows already opened keep the terms they opened with.
    SetOffer { token: Tid, kind: u8, terms: Option<u8> },
    /// Not a transfer. Sets or clears the sender's own standing order
    /// for merkle events on the row at `addr`: the trustee the
    /// trustee's, the beneficiary the beneficiary's. Where there is no
    /// row and the sender is the address's trustee, setting the order
    /// OPENS the row, empty: this is how an escrow is set up before it
    /// is funded. `terms`: the terms it opens with, if the trustee
    /// gives them.
    SetOrder { token: Tid, addr: Addr, on: bool, terms: Option<u8> },
    /// Not a transfer. The issuer sets or clears the freeze bit of the
    /// row at `addr`.
    Freeze { token: Tid, addr: Addr, frozen: bool },
    /// One of a token's `token_flag` settings, by bit number. Issuer only.
    SetTokenConf { token: Tid, index: u8, enabled: bool },
    /// The token's icon: a file already stored, by its hash. Issuer only.
    SetIcon { token: Tid, hash: Hash, kind: IconType },
    RemoveIcon { token: Tid },
    /// The symbol on a token; 0 for none. The symbol service only: it
    /// owns symbols and says which token each is on.
    SetSymbol { token: Tid, symbol: Account },
}

/// Runs one action as `sender`. (`_service`, the token service's own
/// account, is no longer looked at: no rule names it.) On `Err` the caller must discard everything the ledger was
/// told to do: on chain the transaction aborts.
pub fn execute<L: Ledger>(l: &mut L, _service: Account, sender: Account, action: &Action) -> Result<Option<Tid>> {
    match action {
        Action::Create { precision, max_issued, flags } => create(l, sender, *precision, *max_issued, *flags).map(Some),
        Action::Mint { token, amount, memo } => {
            transfer(l, sender, *token, None, &Addr::unissued(sender), &Addr::own(sender), *amount, memo, &[], 0, None)
        }
        Action::Burn { token, amount, memo } => {
            // The retired address is the issuer's, and the token row says
            // who that is. The row is handed on: it is read once.
            let t = get_token(l, *token)?;
            transfer(l, sender, *token, Some(t), &Addr::own(sender), &Addr::retired(t.issuer), *amount, memo, &[], 0, None)
        }
        Action::Transfer { token, from, to, amount, memo, data, flags } => {
            transfer(l, sender, *token, None, from, to, *amount, memo, data, *flags, None)
        }
        Action::Deposit { token, from, to, amount, memo, data, flags, terms } => {
            transfer(l, sender, *token, None, from, to, *amount, memo, data, *flags, Some(*terms))
        }
        Action::SetHolder { token, account, holder } => set_holder(l, sender, *token, *account, *holder),
        Action::Accept { token } => accept(l, sender, *token),
        Action::SetState { token, state } => set_state(l, sender, *token, *state),
        Action::SetOffer { token, kind, terms } => set_offer(l, sender, *token, *kind, *terms),
        Action::SetOrder { token, addr, on, terms } => set_order(l, sender, *token, addr, *on, *terms),
        Action::Freeze { token, addr, frozen } => freeze(l, sender, *token, addr, *frozen),
        Action::SetTokenConf { token, index, enabled } => set_token_conf(l, sender, *token, *index, *enabled),
        Action::SetIcon { token, hash, kind } => set_icon(l, sender, *token, hash, *kind),
        Action::RemoveIcon { token } => remove_icon(l, sender, *token),
        Action::SetSymbol { token, symbol } => set_symbol(l, sender, *token, *symbol),
    }
}

// ---- helpers ----

pub(crate) fn get_token<L: Ledger>(l: &L, id: Tid) -> Result<Token> {
    l.token(id).ok_or(Error::TokenNotFound)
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
    require(a.kind <= kind::RETIRED || a.kind >= kind::FIRST_FREE, Error::BadAddress)?;
    require(!a.is_of_token() || (a.trustee == a.beneficiary && a.tag == 0), Error::BadAddress)
}

/// One row as an action has it: as it was stored, and as it is by now.
struct Slot {
    addr: Addr,
    /// As it was read: `None` is no row.
    was: Option<Row>,
    now: Option<Row>,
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
    t_changed: bool,
    rows: Vec<Slot>,
}

impl<'a, L: Ledger> Work<'a, L> {
    fn new(l: &'a mut L, token: Tid, t: Option<Token>) -> Self {
        Work { l, token, t: t.map(Some), t_changed: false, rows: Vec::new() }
    }
    /// The slot of the row at `addr`, read if this action has not yet.
    fn slot(&mut self, addr: &Addr) -> usize {
        match self.rows.iter().position(|s| s.addr == *addr) {
            Some(i) => i,
            None => {
                let row = self.l.row(self.token, addr);
                self.rows.push(Slot { addr: *addr, was: row, now: row });
                self.rows.len() - 1
            }
        }
    }
    fn row(&mut self, addr: &Addr) -> Option<Row> {
        let i = self.slot(addr);
        self.rows[i].now
    }
    fn peek_token(&mut self) -> Option<Token> {
        if self.t.is_none() {
            self.t = Some(self.l.token(self.token));
        }
        self.t.unwrap()
    }
    fn tok(&mut self) -> Result<Token> {
        self.peek_token().ok_or(Error::TokenNotFound)
    }
    fn set_tok(&mut self, t: Token) {
        self.t = Some(Some(t));
        self.t_changed = true;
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
    /// for, then the token row. A row that is empty by the removal rule
    /// (`Row::is_empty`) is removed.
    fn finish(self) {
        for slot in &self.rows {
            let now = slot.now.filter(|row| !row.is_empty(&slot.addr));
            if now != slot.was {
                self.l.set_row(self.token, &slot.addr, now.as_ref(), slot.was.is_some());
            }
        }
        if self.t_changed {
            if let Some(Some(t)) = &self.t {
                self.l.set_token(t);
            }
        }
    }
}

pub(crate) fn emit_supply<L: Ledger>(l: &mut L, token: &Token) {
    l.emit(Audience::Public, Event::Supply { token: token.id, issued: token.issued, retired: token.retired });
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
fn create<L: Ledger>(l: &mut L, sender: Account, precision: u8, max_issued: Amount, flags: u8) -> Result<Tid> {
    require(precision <= MAX_PRECISION, Error::BadPrecision)?;
    require(max_issued > 0, Error::ZeroAmount)?;
    require(flags & !token_flag::ALL == 0, Error::BadFlag)?;
    // (A token that is open to all has no holders to choose.)
    require(flags & token_flag::APPROVES_HOLDERS == 0 || flags & token_flag::OPEN_TO_ALL == 0, Error::OpenToAll)?;
    let mut config = l.config();
    let id = config.last_token.checked_add(1).ok_or(Error::TooManyTokens)?;
    config.last_token = id;
    l.set_config(&config);
    l.set_token(&Token { id, precision, flags, issuer: sender, issued: 0, retired: 0, max_issued, symbol: 0 });
    l.list_issued(sender, id);
    l.emit(Audience::Public, Event::TokenCreated { token: id, precision, max_issued, issuer: sender, flags });
    open_balance(l, id, sender, sender, flags);
    Ok(id)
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
fn leave<L: Ledger>(w: &mut Work<L>, sender: Account, from: &Addr, amount: Amount) -> Result<Source> {
    if from.is_of_token() {
        let t = w.tok()?;
        require(from.kind == kind::UNISSUED, Error::MayNotWithdraw)?;
        require(t.issuer == sender && from.trustee == sender, Error::NotOwner)?;
        require(t.max_issued - t.issued >= amount, Error::SupplyExceeded)?;
        return Ok(Source::Unissued);
    }
    let party = from.has(sender);
    if !party {
        require(w.right(sender), Error::Unauthorized)?;
    }
    let i = w.slot(from);
    let row = w.rows[i].now.ok_or(Error::Insufficient)?;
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
#[allow(clippy::too_many_arguments)]
fn arrive<L: Ledger>(
    w: &mut Work<L>,
    sender: Account,
    from: &Addr,
    to: &Addr,
    amount: Amount,
    memo: &str,
    data: &[u8],
    flags: u8,
    expect: Option<u8>,
) -> Result<Dest> {
    let wait = flags & flag::WAIT != 0;
    if to.kind == kind::RETIRED {
        // Retired: lands, from anyone who could take the funds. The
        // address must name the issuer.
        require(!wait, Error::NoAckHere)?;
        let t = w.tok()?;
        require(to.trustee == t.issuer, Error::BadAddress)?;
        return Ok(Dest::Retired);
    }
    let i = w.slot(to);
    let row = w.rows[i].now;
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
            return Ok(Dest::Row(i, *to, terms::OWN));
        }
        require(row.is_some() || w.l.account_exists(account), Error::NoSuchAccount)?;
        let arrival = row.map_or(0, |r| r.terms);
        require(arrival & terms::REFUSES == 0, Error::Rejected)?;
        if arrival & terms::ANYONE_DEPOSITS != 0 && !wait {
            return Ok(Dest::Row(i, *to, terms::OWN));
        }
        // It waits: the sender holds it for the receiver, in a temporary
        // escrow of its own.
        let mut about = Vec::with_capacity(96 + memo.len() + data.len());
        for a in [from, to] {
            about.extend_from_slice(&a.trustee.to_le_bytes());
            about.extend_from_slice(&a.beneficiary.to_le_bytes());
            about.push(a.kind);
            about.extend_from_slice(&a.tag.to_le_bytes());
        }
        about.extend_from_slice(&w.token.to_le_bytes());
        // The amount too: two transfers in one transaction that differ
        // only in it are two transfers, each to be taken or sent back by
        // itself.
        about.extend_from_slice(&amount.to_le_bytes());
        about.push(memo.len() as u8);
        about.extend_from_slice(memo.as_bytes());
        about.extend_from_slice(data);
        let tag = w.l.pending_tag(&about);
        let waiting = Addr::tagged(sender, account, kind::PENDING, tag);
        let j = w.slot(&waiting);
        // (One alike in everything in this transaction, frozen since.)
        if w.rows[j].now.is_some_and(|r| r.orders & orders::FROZEN != 0) {
            require(!w.freeze_binds(sender), Error::Frozen)?;
        }
        return Ok(Dest::Row(j, waiting, terms::WAITING));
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
                // terms, never the depositor's.
                Some(offered) => offered,
                // No offer: only its trustee opens it, by its own act;
                // and a trustee holds only a token it has accepted. (A
                // trustee with an offer accepted before it could offer.)
                None => {
                    require(sender == to.trustee, Error::NotOpen)?;
                    require(w.row(&Addr::own(to.trustee)).is_some(), Error::NotAccepted)?;
                    terms::DEFAULT
                }
            }
        }
    };
    // THE TERMS THE DEPOSITOR EXPECTS, where it states them and pays into
    // somebody else's namespace: the row's own, or those it opens with.
    if let Some(expected) = expect {
        require(sender == to.trustee || opens_with == expected, Error::TermsDiffer)?;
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
                require(theirs.map_or(0, |r| r.terms) & terms::REFUSES == 0, Error::Rejected)?;
            }
        } else {
            require(w.right(sender), Error::NoDeposits)?;
        }
    }
    Ok(Dest::Row(i, *to, opens_with))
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
/// `t` is the token row if the caller has read it already. `expect`:
/// the terms a depositor expects of the escrow it pays into
/// (`Action::Deposit`).
#[allow(clippy::too_many_arguments)]
fn transfer<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    t: Option<Token>,
    from: &Addr,
    to: &Addr,
    amount: Amount,
    memo: &str,
    data: &[u8],
    flags: u8,
    expect: Option<u8>,
) -> Result<Option<Tid>> {
    require(amount > 0, Error::ZeroAmount)?;
    check_memo(memo)?;
    require(data.len() <= MAX_DATA, Error::DataTooLong)?;
    require(data.is_empty() || l.data_ok(data), Error::BadData)?;
    require(flags & !flag::ALL == 0, Error::BadFlags)?;
    check_addr(from)?;
    check_addr(to)?;
    require(from != to, Error::SameAddress)?;
    // A transfer that waits is made by a transfer; nobody deposits into
    // one. And nothing is put back into unissued.
    require(!to.is_pending() && to.kind != kind::UNISSUED, Error::ReservedType)?;

    let mut w = Work::new(l, token, t);
    // EVERY TRANSFER READS THE TOKEN'S RECORD, once, first (owner): its
    // issuer and its settings are what the rest is judged by.
    let record = w.tok()?;
    let source = leave(&mut w, sender, from, amount)?;
    let dest = arrive(&mut w, sender, from, to, amount, memo, data, flags, expect)?;

    // ---- move them ----
    let (from_terms, from_orders) = match source {
        Source::Unissued => {
            let mut t = w.tok()?;
            t.issued += amount; // (`leave` checked it against max_issued)
            w.set_tok(t);
            (0, 0)
        }
        Source::Row(i) => {
            let row = w.rows[i].now.as_mut().ok_or(Error::Insufficient)?;
            row.amount -= amount; // (`leave` checked it)
            (if from.is_own() { 0 } else { row.terms }, row.orders)
        }
    };
    let (now_at, to_terms) = match dest {
        Dest::Retired => {
            let mut t = w.tok()?;
            t.retired = t.retired.checked_add(amount).ok_or(Error::Overflow)?;
            w.set_tok(t);
            (*to, 0)
        }
        Dest::Row(i, at, opens_with) => {
            let row = w.rows[i].now.get_or_insert(Row { amount: 0, terms: opens_with, orders: 0 });
            row.amount = row.amount.checked_add(amount).ok_or(Error::Overflow)?;
            (at, if at.is_own() { 0 } else { row.terms })
        }
    };
    let supply = if w.t_changed { w.t.flatten() } else { None };
    w.finish();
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
    if let Some(t) = supply {
        emit_supply(l, &t);
    }
    if flags & flag::PROVE != 0 || from_orders & orders::PROVES != 0 {
        l.prove(token, from, &now_at, amount, memo, data);
    }
    Ok(None)
}

// ---- what is not a transfer: an address's settings ----

/// ACCEPTING A TOKEN. The balance row is the record: opened here, at
/// zero, and never removed. Accepting again is nothing. (The token row
/// is read: no row is made for a token that does not exist.)
///
/// THE ISSUER'S SAY. Unless the token is open to all: an account the
/// issuer rejected in advance is refused; and where the issuer chooses
/// its holders (`APPROVES_HOLDERS`), an account is accepted only if the
/// issuer approved it in advance or, with nothing recorded for it, the
/// issuer's service approves now ([`Ledger::holder_asks`], the one call
/// this service makes to an issuer). THE ROW IS WRITTEN AFTER THE CALL
/// RETURNS: whatever the issuer's service does while it is asked, the
/// account holds nothing yet.
fn accept<L: Ledger>(l: &mut L, sender: Account, token: Tid) -> Result<Option<Tid>> {
    let t = get_token(l, token)?;
    if l.row(token, &Addr::own(sender)).is_some() {
        return Ok(None);
    }
    if t.flags & token_flag::OPEN_TO_ALL == 0 {
        match l.holder(token, sender) {
            Some(Holder::Rejected) => return Err(Error::HolderRejected),
            Some(Holder::Approved) => {}
            None => {
                if t.flags & token_flag::APPROVES_HOLDERS != 0 {
                    require(l.holder_asks(t.issuer, token, sender), Error::NotApproved)?;
                }
            }
        }
    }
    open_balance(l, token, sender, t.issuer, t.flags);
    Ok(None)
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
    let readers = if told != 0 && told != account { vec![account, told] } else { vec![account] };
    l.emit(Audience::of(&dedup(readers)), Event::Accepted { token, account, issuer: told });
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
fn set_holder<L: Ledger>(l: &mut L, sender: Account, token: Tid, account: Account, holder: Option<Holder>) -> Result<Option<Tid>> {
    let t = get_token(l, token)?;
    require_owner(&t, sender)?;
    if holder.is_some() {
        require(t.flags & token_flag::OPEN_TO_ALL == 0, Error::OpenToAll)?;
    }
    let was = l.holder(token, account);
    if was != holder {
        if was.is_none() {
            require(l.account_exists(account), Error::NoSuchAccount)?;
        }
        l.set_holder(token, account, holder);
        l.emit(
            Audience::of(&dedup(vec![account, sender])),
            Event::HolderSet { token, account, issuer: sender, holder: Holder::to_u8(holder) },
        );
    }
    Ok(None)
}

fn set_state<L: Ledger>(l: &mut L, sender: Account, token: Tid, state: State) -> Result<Option<Tid>> {
    let own = Addr::own(sender);
    let mut w = Work::new(l, token, None);
    // (An account that has not accepted the token has no balance to
    // set: what is sent to it is held under its sender.)
    let mut row = w.row(&own).ok_or(Error::NotAccepted)?;
    if State::of(row.terms) != state {
        row.terms = row.terms & !terms::ARRIVAL | state.bits();
        let i = w.slot(&own);
        w.rows[i].now = Some(row);
        w.finish();
        l.emit(Audience::of(&[sender]), Event::StateSet { account: sender, token, state });
    }
    Ok(None)
}

fn set_offer<L: Ledger>(l: &mut L, sender: Account, token: Tid, kind_: u8, offered: Option<u8>) -> Result<Option<Tid>> {
    get_token(l, token)?;
    require(kind_ == kind::NONE || kind_ >= kind::FIRST_FREE, Error::ReservedType)?;
    if let Some(offered) = offered {
        check_terms(offered)?;
        // A trustee holds only a token it has accepted.
        require(l.row(token, &Addr::own(sender)).is_some(), Error::NotAccepted)?;
    }
    if l.offer(sender, token, kind_) != offered {
        l.set_offer(sender, token, kind_, offered);
        l.emit(Audience::Public, Event::OfferSet { trustee: sender, token, kind: kind_, terms: offered });
    }
    Ok(None)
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
/// transfers. It never changes an amount or the freeze bit. One get,
/// one put; the token row is read only to open a row.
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
) -> Result<Option<Tid>> {
    check_addr(addr)?;
    require(addr.has(sender), Error::Unauthorized)?;
    require(!addr.is_of_token(), Error::BadAddress)?;
    let mine = if addr.trustee == sender { orders::TRUSTEE_PROVES } else { 0 }
        | if addr.beneficiary == sender { orders::BENEFICIARY_PROVES } else { 0 };
    let mut w = Work::new(l, token, None);
    let i = w.slot(addr);
    let mut row = match w.rows[i].now {
        Some(row) => {
            require(given.is_none_or(|given| given == row.terms), Error::BadSettings)?;
            row
        }
        // Clearing where there is no row is nothing.
        None if !on => return Ok(None),
        None => {
            require(!addr.is_pending(), Error::ReservedType)?;
            // (No row is made for a token that does not exist.)
            w.tok()?;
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
                        require(given.is_none_or(|given| given == offered), Error::BadSettings)?;
                        offered
                    }
                    (None, Some(given)) => {
                        check_terms(given)?;
                        given
                    }
                    (None, None) => terms::DEFAULT,
                }
            };
            Row { amount: 0, terms: opens_with, orders: 0 }
        }
    };
    let orders = if on { row.orders | mine } else { row.orders & !mine };
    if orders != row.orders {
        row.orders = orders;
        w.rows[i].now = Some(row);
        w.finish();
        l.emit(
            readers(&[addr]),
            Event::OrdersSet { token, addr: *addr, terms: if addr.is_own() { 0 } else { row.terms }, orders },
        );
    }
    Ok(None)
}

/// THE FREEZE BIT is the issuer's: only the token's issuer sets and
/// clears it. Setting it is refused once the token is `UNFREEZABLE`;
/// clearing never is. Only a row that exists is frozen: an escrow that
/// is not open has no terms, and an account that has not accepted the
/// token has no balance and can be paid nothing.
fn freeze<L: Ledger>(l: &mut L, sender: Account, token: Tid, addr: &Addr, frozen: bool) -> Result<Option<Tid>> {
    let t = get_token(l, token)?;
    require_owner(&t, sender)?;
    check_addr(addr)?;
    require(!addr.is_of_token(), Error::BadAddress)?;
    require(!frozen || t.flags & token_flag::UNFREEZABLE == 0, Error::Unfreezable)?;
    let mut w = Work::new(l, token, Some(t));
    let i = w.slot(addr);
    let mut row = match w.rows[i].now {
        Some(row) => row,
        None if !frozen => return Ok(None),
        // Nothing is frozen where there is no row: an escrow that is not
        // open has no terms, and a balance that is not there is that of
        // an account that has not accepted the token, where nothing can
        // land.
        None => return Err(if addr.is_own() { Error::NotAccepted } else { Error::NotOpen }),
    };
    if (row.orders & orders::FROZEN != 0) != frozen {
        row.orders = if frozen { row.orders | orders::FROZEN } else { row.orders & !orders::FROZEN };
        w.rows[i].now = Some(row);
        w.finish();
        l.emit(
            readers(&[addr]),
            Event::OrdersSet { token, addr: *addr, terms: if addr.is_own() { 0 } else { row.terms }, orders: row.orders },
        );
    }
    Ok(None)
}

// ---- a token's settings ----

fn set_token_conf<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    index: u8,
    enabled: bool,
) -> Result<Option<Tid>> {
    let mut t = get_token(l, token)?;
    require_owner(&t, sender)?;
    require(index < 8 && (1u8 << index) & token_flag::ALL != 0, Error::BadFlag)?;
    let bit = 1u8 << index;
    // Given when the token was created, or never; and never taken off.
    require(bit & token_flag::AT_CREATION == 0, Error::FixedAtCreation)?;
    let mut flags = if enabled { t.flags | bit } else { t.flags & !bit };
    require(t.flags & !flags & token_flag::ONE_WAY == 0, Error::OneWayFlag)?;
    // Open to all: the issuer chooses no holders, now or later.
    if flags & token_flag::OPEN_TO_ALL != 0 {
        require(bit != token_flag::APPROVES_HOLDERS || !enabled, Error::OpenToAll)?;
        flags &= !token_flag::APPROVES_HOLDERS;
    }
    if flags != t.flags {
        t.flags = flags;
        l.set_token(&t);
        l.emit(Audience::Public, Event::TokenFlagsSet { token, flags });
    }
    Ok(None)
}

fn set_icon<L: Ledger>(l: &mut L, sender: Account, token: Tid, hash: &Hash, kind: IconType) -> Result<Option<Tid>> {
    let t = get_token(l, token)?;
    require_owner(&t, sender)?;
    let size = l.file_size(hash).ok_or(Error::IconMissing)?;
    require(size <= MAX_ICON_SIZE, Error::IconTooLarge)?;
    l.link_icon(token, kind, hash);
    l.set_icon(token, Some(*hash));
    l.emit(Audience::Public, Event::IconSet { token, hash: *hash });
    Ok(None)
}

fn remove_icon<L: Ledger>(l: &mut L, sender: Account, token: Tid) -> Result<Option<Tid>> {
    let t = get_token(l, token)?;
    require_owner(&t, sender)?;
    require(l.icon(token).is_some(), Error::NoIcon)?;
    l.unlink_icon(token);
    l.set_icon(token, None);
    l.emit(Audience::Public, Event::IconRemoved { token });
    Ok(None)
}

fn set_symbol<L: Ledger>(l: &mut L, sender: Account, token: Tid, symbol: Account) -> Result<Option<Tid>> {
    require(sender == l.symbol_service(), Error::Unauthorized)?;
    let mut t = get_token(l, token)?;
    if t.symbol != symbol {
        t.symbol = symbol;
        l.set_token(&t);
        l.emit(Audience::Public, Event::SymbolSet { token, symbol });
    }
    Ok(None)
}
