//! Every state change of the token service (gofractally/psibase#2325).
//!
//! One action moves funds: `Transfer`, from one address to another. It is
//! checked in two independent halves: may these funds LEAVE `from` (the
//! sender is its trustee, or its beneficiary where the escrow lets the
//! beneficiary withdraw), and what happens when they ARRIVE at `to` (they
//! land, they wait, or the transfer fails).
//!
//! A transfer that waits IS an escrow: the sender holds the funds for the
//! receiver, the receiver may take them (accept), either may send them
//! back, and they move only in full.

use crate::events::{Audience, Event};
use crate::ledger::{claimable, is_inline, Addr, IconType, Inline, Ledger, Offer, Record, Row, Token};
use crate::owned::{self, moved};
use crate::{
    kind, setting, token_flag, Account, Amount, Error, Hash, Nid, Result, State, Tid, MAX_DATA,
    MAX_ICON_SIZE, MAX_INLINE, MAX_MEMO, MAX_PRECISION,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// A new token, owned by the sender. Gives its number.
    Create { precision: u8, max_issued: Amount },
    /// The owner makes `amount` new tokens, into its own balance.
    Mint { token: Tid, amount: Amount, memo: String },
    /// Destroys `amount` of the sender's own balance.
    Burn { token: Tid, amount: Amount, memo: String },
    /// The token's owner destroys `amount` at an address.
    Recall { token: Tid, from: Addr, amount: Amount, memo: String },
    /// Moves `amount` of `token` from one address to another. With
    /// `require_ack`, a transfer to an account's balance waits to be
    /// accepted even where it would have landed at once.
    Transfer {
        token: Tid,
        from: Addr,
        to: Addr,
        amount: Amount,
        memo: String,
        data: Vec<u8>,
        require_ack: bool,
    },
    /// From the `nft` service and nobody else: an NFT this service issued
    /// moved, by somebody else's act. `what` is one of `owned::moved`.
    /// Keeps the lists of who controls which token.
    NftMoved { nft: Nid, what: u8, from: Account, to: Account },
    /// What the sender does with deposits of this token to its balance
    /// from now on. What it holds and what already waits are untouched.
    SetState { token: Tid, state: State },
    /// The sender, as a trustee, offers escrows of a type in this token
    /// to anyone, with these settings; `None` withdraws the offer.
    /// Escrows already opened keep the settings they were opened with.
    SetOffer { token: Tid, kind: u8, settings: Option<u8> },
    /// One of a token's `token_flag` settings, by bit number. Owner only.
    SetTokenConf { token: Tid, index: u8, enabled: bool },
    /// The token's icon: a file already stored, by its hash. Owner only.
    SetIcon { token: Tid, hash: Hash, kind: IconType },
    RemoveIcon { token: Tid },
    /// The symbol on a token; 0 for none. The symbol service only: it
    /// owns symbols and says which token each is on.
    SetSymbol { token: Tid, symbol: Account },
}

/// Runs one action as `sender`. `service` is the token service's own
/// account. On `Err` the caller must discard everything the ledger was
/// told to do: on chain the transaction aborts.
pub fn execute<L: Ledger>(
    l: &mut L,
    service: Account,
    sender: Account,
    action: &Action,
) -> Result<Option<Tid>> {
    match action {
        Action::Create { precision, max_issued } => {
            create(l, service, sender, *precision, *max_issued).map(Some)
        }
        Action::Mint { token, amount, memo } => mint(l, sender, *token, *amount, memo),
        Action::Burn { token, amount, memo } => burn(l, sender, *token, *amount, memo),
        Action::Recall { token, from, amount, memo } => {
            recall(l, sender, *token, from, *amount, memo)
        }
        Action::Transfer { token, from, to, amount, memo, data, require_ack } => {
            transfer(l, sender, *token, from, to, *amount, memo, data, *require_ack)
        }
        Action::NftMoved { nft, what, from, to } => nft_moved(l, sender, *nft, *what, *from, *to),
        Action::SetState { token, state } => set_state(l, sender, *token, *state),
        Action::SetOffer { token, kind, settings } => {
            set_offer(l, sender, *token, *kind, *settings)
        }
        Action::SetTokenConf { token, index, enabled } => {
            set_token_conf(l, sender, *token, *index, *enabled)
        }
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

fn is_owner<L: Ledger>(l: &L, token: &Token, account: Account) -> bool {
    l.nft_owner(token.nft) == Some(account)
}

pub(crate) fn require_owner<L: Ledger>(l: &L, token: &Token, account: Account) -> Result<()> {
    require(is_owner(l, token, account), Error::NotOwner)
}

/// An address is two accounts and a type. A tag needs a type: with none,
/// `trustee.beneficiary` is the only escrow there is.
pub(crate) fn check_addr(a: &Addr) -> Result<()> {
    require(a.trustee != 0 && a.beneficiary != 0, Error::BadAddress)?;
    require(a.tag == 0 || a.kind != kind::NONE, Error::BadAddress)
}

/// The balance records one action touches, read once and written once.
/// An account can be several things in one transfer (the sender, the
/// trustee of one address and the beneficiary of the other), and each of
/// those changes the same record.
///
/// The escrows with rows of their own likewise: a row is read when the
/// escrow is looked for (`find`), changed here, and written once at the
/// end (gofractally/psibase#2402). `None` is no row.
struct Work<'a, L: Ledger> {
    l: &'a mut L,
    token: Tid,
    records: Vec<(Account, Record, bool)>,
    rows: Vec<(Addr, Option<Row>, bool)>,
}

impl<'a, L: Ledger> Work<'a, L> {
    fn new(l: &'a mut L, token: Tid) -> Self {
        Work { l, token, records: Vec::new(), rows: Vec::new() }
    }
    /// The row of the escrow at `addr`, as this action has it by now, and
    /// whether the action changed it.
    fn row(&mut self, addr: &Addr) -> &mut (Addr, Option<Row>, bool) {
        let i = match self.rows.iter().position(|(a, _, _)| a == addr) {
            Some(i) => i,
            None => {
                let row = self.l.row(self.token, addr);
                self.rows.push((*addr, row, false));
                self.rows.len() - 1
            }
        };
        &mut self.rows[i]
    }
    fn slot(&mut self, account: Account) -> usize {
        if let Some(i) = self.records.iter().position(|(a, _, _)| *a == account) {
            return i;
        }
        let record = self.l.record(account, self.token).unwrap_or_default();
        self.records.push((account, record, false));
        self.records.len() - 1
    }
    fn peek(&mut self, account: Account) -> &Record {
        let i = self.slot(account);
        &self.records[i].1
    }
    fn record(&mut self, account: Account) -> &mut Record {
        let i = self.slot(account);
        self.records[i].2 = true;
        &mut self.records[i].1
    }
    /// Whether the account has anything of this token, or exists at all:
    /// funds are not sent to a name that is nobody's.
    fn known(&mut self, account: Account) -> bool {
        !self.peek(account).is_empty() || self.l.account_exists(account)
    }
    /// Writes what changed: the rows in the order they were first looked
    /// for (where the funds left, then where they went), then the records.
    ///
    /// Each row is written once, as it is at the end. That is every write
    /// the rules made when they wrote a row as they went, but for one
    /// case: a transfer that leaves a row and arrives at the same row.
    /// Then the row was removed and made again (two writes), and is now
    /// written once. This service's rows and its event are the same; what
    /// the chain makes of the writes is not (each write that changes what
    /// is stored is told to the resource service, which charges and frees
    /// by it: a row freed and a row made are not one row that changed
    /// size). The case cannot arise: `from` and `to` differ, so it is only
    /// a transfer that waits under the tag of the transfer it leaves, and
    /// a tag is the first 16 bytes of sha256(transaction id, `about`),
    /// where `about` holds `from` and with it that very tag: a hash that
    /// contains itself, 2^-128 a try.
    fn finish(self) {
        for (addr, row, changed) in &self.rows {
            if *changed {
                self.l.set_row(self.token, addr, row.as_ref());
            }
        }
        for (account, record, changed) in &self.records {
            if *changed {
                let stored = (!record.is_empty()).then_some(record);
                self.l.set_record(*account, self.token, stored);
            }
        }
    }
}

/// An escrow as it is stored.
#[derive(Clone, Copy)]
struct Found {
    amount: Amount,
    settings: u8,
    inline: bool,
}

fn find<L: Ledger>(w: &mut Work<L>, addr: &Addr) -> Option<Found> {
    if addr.tag == 0 {
        if let Some(e) = w.peek(addr.beneficiary).inline(addr.trustee, addr.kind) {
            return Some(Found { amount: e.amount, settings: e.settings, inline: true });
        }
    }
    w.row(addr).1.as_ref().map(|r| Found { amount: r.amount, settings: r.settings, inline: false })
}

/// Takes `amount` out of an escrow. It goes when it is empty, unless it
/// is kept at zero.
fn take<L: Ledger>(w: &mut Work<L>, addr: &Addr, found: Found, amount: Amount) -> Result<()> {
    let left = found.amount.checked_sub(amount).ok_or(Error::Insufficient)?;
    let gone = left == 0 && found.settings & setting::KEEP_ZERO == 0;
    let trustee = w.record(addr.trustee);
    trustee.held_for_others = trustee.held_for_others.checked_sub(amount).ok_or(Error::Insufficient)?;
    if claimable(found.settings) {
        let beneficiary = w.record(addr.beneficiary);
        beneficiary.held_for_me = beneficiary.held_for_me.checked_sub(amount).ok_or(Error::Insufficient)?;
    }
    if found.inline {
        let list = &mut w.record(addr.beneficiary).claimable;
        if gone {
            list.retain(|e| !(e.trustee == addr.trustee && e.kind == addr.kind));
        } else if let Some(e) = list.iter_mut().find(|e| e.trustee == addr.trustee && e.kind == addr.kind) {
            e.amount = left;
        }
    } else {
        let (_, row, changed) = w.row(addr);
        *changed = true;
        // (`found` is this row as it was read: it is there.)
        match row {
            Some(row) if !gone => row.amount = left,
            _ => *row = None,
        }
    }
    Ok(())
}

/// Puts `amount` into an escrow: the one `found`, or a new one with
/// `settings`, which keeps the memo and data of the transfer opening it.
/// Says whether the escrow is kept in its beneficiary's record (`true`)
/// or has a row of its own.
fn put<L: Ledger>(
    w: &mut Work<L>,
    addr: &Addr,
    found: Option<Found>,
    settings: u8,
    amount: Amount,
    memo: &str,
    data: &[u8],
) -> Result<bool> {
    let settings = found.map_or(settings, |f| f.settings);
    let trustee = w.record(addr.trustee);
    trustee.held_for_others = trustee.held_for_others.checked_add(amount).ok_or(Error::Overflow)?;
    if claimable(settings) {
        let beneficiary = w.record(addr.beneficiary);
        beneficiary.held_for_me = beneficiary.held_for_me.checked_add(amount).ok_or(Error::Overflow)?;
    }
    // A new escrow of the kind that lives in its beneficiary's record
    // goes there while the record has room, and has a row of its own once
    // it is full. Being full refuses nobody: anyone can open escrows in an
    // account's name (a trustee, on its own offer), so a limit that
    // refused would be one account's to use up for another.
    let inline = match found {
        Some(f) => f.inline,
        None => is_inline(addr, settings) && w.peek(addr.beneficiary).claimable.len() < MAX_INLINE,
    };
    if inline {
        let list = &mut w.record(addr.beneficiary).claimable;
        match list.iter_mut().find(|e| e.trustee == addr.trustee && e.kind == addr.kind) {
            Some(e) => e.amount = e.amount.checked_add(amount).ok_or(Error::Overflow)?,
            None => list.push(Inline { trustee: addr.trustee, kind: addr.kind, amount, settings }),
        }
    } else {
        let (_, row, changed) = w.row(addr);
        match row {
            Some(row) => row.amount = row.amount.checked_add(amount).ok_or(Error::Overflow)?,
            // A row keeps the memo and data of the transfer that opened
            // it, where the escrow has a tag or cannot be withdrawn from.
            // One that is in a row only because the record was full keeps
            // none, as it would have kept none there.
            None if is_inline(addr, settings) => {
                *row = Some(Row { amount, settings, memo: String::new(), data: Vec::new() })
            }
            None => *row = Some(Row { amount, settings, memo: memo.into(), data: data.into() }),
        }
        *changed = true;
    }
    Ok(inline)
}

fn add_own<L: Ledger>(w: &mut Work<L>, account: Account, amount: Amount) -> Result<()> {
    let record = w.record(account);
    record.own = record.own.checked_add(amount).ok_or(Error::Overflow)?;
    Ok(())
}

fn sub_own<L: Ledger>(w: &mut Work<L>, account: Account, amount: Amount) -> Result<()> {
    let record = w.record(account);
    record.own = record.own.checked_sub(amount).ok_or(Error::Insufficient)?;
    Ok(())
}

pub(crate) fn emit_supply<L: Ledger>(l: &mut L, token: &Token) {
    l.emit(
        Audience::Public,
        Event::Supply { token: token.id, issued: token.issued, burned: token.burned },
    );
}

/// Counts `amount` of a token as destroyed. The token is the one the
/// action read when it began: nothing in between writes it.
fn destroyed<L: Ledger>(l: &mut L, mut t: Token, amount: Amount) -> Result<Token> {
    t.burned = t.burned.checked_add(amount).ok_or(Error::Overflow)?;
    l.set_token(&t);
    Ok(t)
}

/// The accounts an event about these addresses is for, and `also`.
pub(crate) fn readers(addresses: &[&Addr], also: &[Account]) -> Audience {
    let mut accounts: Vec<Account> = also.to_vec();
    for a in addresses {
        accounts.push(a.trustee);
        accounts.push(a.beneficiary);
    }
    accounts.sort_unstable();
    accounts.dedup();
    Audience::of(&accounts)
}

// ---- tokens ----

fn create<L: Ledger>(
    l: &mut L,
    service: Account,
    sender: Account,
    precision: u8,
    max_issued: Amount,
) -> Result<Tid> {
    require(precision <= MAX_PRECISION, Error::BadPrecision)?;
    require(max_issued > 0, Error::ZeroAmount)?;
    let mut config = l.config();
    // (An account's list of its tokens holds a number in 31 bits.)
    let id = config.last_token.checked_add(1).filter(|id| *id <= owned::MAX_TOKEN).ok_or(Error::TooManyTokens)?;
    config.last_token = id;
    l.set_config(&config);
    let nft = l.nft_mint();
    l.set_token(&Token { id, precision, flags: 0, nft, issued: 0, burned: 0, max_issued, symbol: 0 });
    // Ownership is offered to the creator: nobody is made an owner
    // without accepting it (the nft service decides whether that takes
    // an act of the creator's). The service itself holds what it mints.
    if sender != service {
        l.nft_credit(nft, sender, id);
        // This service is not told of what it does itself: it records it.
        // The creator has the NFT already if it takes NFTs as they come,
        // and has been offered it otherwise.
        let taken = l.nft_owner(nft) == Some(sender);
        owned::put(l, sender, id, !taken);
    } else {
        owned::put(l, service, id, false);
    }
    l.emit(Audience::Public, Event::TokenCreated { token: id, precision, max_issued, nft });
    Ok(id)
}

/// An NFT of this service's moved, as `nft` tells it. Nothing here can
/// refuse: an account's list has no limit, taking out what is not there
/// is nothing, and an NFT that is no token's is not this function's
/// business. (The issuer of an NFT may refuse a movement by failing this
/// call; this issuer never does.)
fn nft_moved<L: Ledger>(l: &mut L, sender: Account, nft: Nid, what: u8, from: Account, to: Account) -> Result<Option<Tid>> {
    require(sender == l.nft_service(), Error::Unauthorized)?;
    let Some(token) = l.token_of_nft(nft) else {
        return Ok(None);
    };
    match what {
        moved::OFFERED => owned::put(l, to, token, true),
        moved::TAKEN_BACK => owned::remove(l, to, token, true),
        moved::TAKEN => {
            owned::remove(l, from, token, false);
            owned::put(l, to, token, false);
        }
        moved::BURNED => owned::remove(l, from, token, false),
        _ => {}
    }
    Ok(None)
}

fn mint<L: Ledger>(l: &mut L, sender: Account, token: Tid, amount: Amount, memo: &str) -> Result<Option<Tid>> {
    let mut t = get_token(l, token)?;
    require_owner(l, &t, sender)?;
    require(amount > 0, Error::ZeroAmount)?;
    check_memo(memo)?;
    t.issued = t.issued.checked_add(amount).ok_or(Error::SupplyExceeded)?;
    require(t.issued <= t.max_issued, Error::SupplyExceeded)?;
    l.set_token(&t);
    let mut w = Work::new(l, token);
    add_own(&mut w, sender, amount)?;
    w.finish();
    l.emit(Audience::of(&[sender]), Event::Minted { token, to: sender, amount, memo: memo.into() });
    emit_supply(l, &t);
    Ok(None)
}

fn burn<L: Ledger>(l: &mut L, sender: Account, token: Tid, amount: Amount, memo: &str) -> Result<Option<Tid>> {
    let t = get_token(l, token)?;
    require(amount > 0, Error::ZeroAmount)?;
    check_memo(memo)?;
    let mut w = Work::new(l, token);
    sub_own(&mut w, sender, amount)?;
    w.finish();
    let t = destroyed(l, t, amount)?;
    l.emit(Audience::of(&[sender]), Event::Burned { token, account: sender, amount, memo: memo.into() });
    emit_supply(l, &t);
    Ok(None)
}

fn recall<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    from: &Addr,
    amount: Amount,
    memo: &str,
) -> Result<Option<Tid>> {
    let t = get_token(l, token)?;
    require_owner(l, &t, sender)?;
    require(t.flags & token_flag::UNRECALLABLE == 0, Error::Unrecallable)?;
    require(amount > 0, Error::ZeroAmount)?;
    check_memo(memo)?;
    check_addr(from)?;
    let mut w = Work::new(l, token);
    let (from_settings, from_has_row) = if from.is_own() {
        sub_own(&mut w, from.trustee, amount)?;
        (0, false)
    } else {
        // The owner takes what it names: an escrow that otherwise moves
        // only in full can lose part of itself to a recall.
        let found = find(&mut w, from).ok_or(Error::Insufficient)?;
        take(&mut w, from, found, amount)?;
        (found.settings, !found.inline)
    };
    w.finish();
    let t = destroyed(l, t, amount)?;
    l.emit(
        readers(&[from], &[sender]),
        Event::Recalled { token, from: *from, from_settings, from_has_row, amount, memo: memo.into() },
    );
    emit_supply(l, &t);
    Ok(None)
}

// ---- moving funds ----

/// What a transfer does on arriving.
enum Arrival {
    /// Into the balance of the account.
    Balance(Account),
    /// Into an escrow: the one found, or a new one with these settings.
    Escrow(Addr, Option<Found>, u8),
}

#[allow(clippy::too_many_arguments)]
fn transfer<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    from: &Addr,
    to: &Addr,
    amount: Amount,
    memo: &str,
    data: &[u8],
    require_ack: bool,
) -> Result<Option<Tid>> {
    get_token(l, token)?;
    require(amount > 0, Error::ZeroAmount)?;
    check_memo(memo)?;
    require(data.len() <= MAX_DATA, Error::DataTooLong)?;
    require(data.is_empty() || l.data_ok(data), Error::BadData)?;
    check_addr(from)?;
    check_addr(to)?;
    require(from != to, Error::SameAddress)?;
    // A transfer that waits is made by a transfer; nobody deposits into one.
    require(!to.is_pending(), Error::ReservedType)?;

    let mut w = Work::new(l, token);

    // ---- may the funds leave `from`? ----
    let source = if from.is_own() {
        require(sender == from.trustee, Error::Unauthorized)?;
        require(w.peek(sender).own >= amount, Error::Insufficient)?;
        None
    } else {
        let found = find(&mut w, from).ok_or(Error::Insufficient)?;
        // The trustee can always move what it holds; the beneficiary only
        // where the escrow lets it.
        if sender != from.trustee {
            require(sender == from.beneficiary, Error::Unauthorized)?;
            require(claimable(found.settings), Error::MayNotWithdraw)?;
        }
        require(found.amount >= amount, Error::Insufficient)?;
        require(
            found.settings & setting::PARTIAL != 0 || amount == found.amount,
            Error::WholeOnly,
        )?;
        Some(found)
    };

    // ---- what happens when they arrive at `to`? ----
    let arrival = if to.is_own() {
        let account = to.trustee;
        require(w.known(account), Error::NoSuchAccount)?;
        if sender == account || from.trustee == account {
            // The account's own act (this is how a waiting transfer is
            // accepted), or funds going back to the account that already
            // held them (a transfer cancelled or sent back, an escrow
            // released): nothing to ask.
            Arrival::Balance(account)
        } else {
            match w.peek(account).state {
                State::Reject => return Err(Error::Rejected),
                State::Accept if !require_ack => Arrival::Balance(account),
                _ => {
                    // It waits: the sender holds it for the receiver.
                    let mut about = Vec::with_capacity(96 + memo.len() + data.len());
                    for a in [from, to] {
                        about.extend_from_slice(&a.trustee.to_le_bytes());
                        about.extend_from_slice(&a.beneficiary.to_le_bytes());
                        about.push(a.kind);
                        about.extend_from_slice(&a.tag.to_le_bytes());
                    }
                    about.extend_from_slice(&token.to_le_bytes());
                    // The amount too: two transfers in one transaction
                    // that differ only in it are two transfers, each to
                    // be taken or sent back by itself. (Without it they
                    // shared a tag and waited as one sum, which moves
                    // only whole.)
                    about.extend_from_slice(&amount.to_le_bytes());
                    about.push(memo.len() as u8);
                    about.extend_from_slice(memo.as_bytes());
                    about.extend_from_slice(data);
                    let tag = w.l.pending_tag(&about);
                    let waiting = Addr::tagged(sender, account, kind::PENDING, tag);
                    let found = find(&mut w, &waiting);
                    Arrival::Escrow(waiting, found, 0)
                }
            }
        }
    } else {
        // An escrow cannot acknowledge by hand, and nothing waits forever.
        require(!require_ack, Error::NoAckHere)?;
        match find(&mut w, to) {
            Some(found) => {
                if sender != to.trustee {
                    require(found.settings & setting::AUTO_DEPOSIT != 0, Error::NoDeposits)?;
                    if sender != to.beneficiary {
                        require(found.settings & setting::THIRD_PARTY != 0, Error::NoDeposits)?;
                        // As when one is opened: nobody is given something
                        // they could withdraw of a token they reject.
                        require(
                            !claimable(found.settings)
                                || w.peek(to.beneficiary).state != State::Reject,
                            Error::Rejected,
                        )?;
                    }
                }
                Arrival::Escrow(*to, Some(found), found.settings)
            }
            None => {
                require(w.known(to.beneficiary), Error::NoSuchAccount)?;
                match w.peek(to.trustee).offer(to.kind) {
                    // The trustee's standing offer opens it, on the
                    // trustee's terms, never the depositor's.
                    Some(settings) => {
                        if sender != to.trustee {
                            require(settings & setting::AUTO_DEPOSIT != 0, Error::NoDeposits)?;
                            if sender != to.beneficiary {
                                require(settings & setting::THIRD_PARTY != 0, Error::NoDeposits)?;
                                // Nobody is given something they could
                                // withdraw of a token they reject; what
                                // cannot be withdrawn (fuel) cannot be
                                // refused.
                                require(
                                    !claimable(settings)
                                        || w.peek(to.beneficiary).state != State::Reject,
                                    Error::Rejected,
                                )?;
                            }
                        }
                        Arrival::Escrow(*to, None, settings)
                    }
                    // No offer: only its trustee opens it, with the
                    // default settings.
                    None => {
                        require(sender == to.trustee, Error::NotOpen)?;
                        Arrival::Escrow(*to, None, 0)
                    }
                }
            }
        }
    };

    // ---- move them ----
    let (from_settings, from_has_row) = source.as_ref().map_or((0, false), |found| (found.settings, !found.inline));
    match source {
        None => sub_own(&mut w, from.trustee, amount)?,
        Some(found) => take(&mut w, from, found, amount)?,
    }
    let (now_at, to_settings, to_has_row) = match arrival {
        Arrival::Balance(account) => {
            add_own(&mut w, account, amount)?;
            (Addr::own(account), 0, false)
        }
        Arrival::Escrow(addr, found, settings) => {
            let in_record = put(&mut w, &addr, found, settings, amount, memo, data)?;
            (addr, found.map_or(settings, |f| f.settings), !in_record)
        }
    };
    w.finish();
    l.emit(
        readers(&[from, &now_at], &[]),
        Event::Transferred {
            token,
            from: *from,
            from_settings,
            from_has_row,
            to: now_at,
            amount,
            to_settings,
            to_has_row,
            memo: memo.into(),
            data: data.into(),
        },
    );
    Ok(None)
}

// ---- an account's settings ----

fn set_state<L: Ledger>(l: &mut L, sender: Account, token: Tid, state: State) -> Result<Option<Tid>> {
    get_token(l, token)?;
    let mut w = Work::new(l, token);
    if w.peek(sender).state != state {
        w.record(sender).state = state;
        w.finish();
        l.emit(Audience::of(&[sender]), Event::StateSet { account: sender, token, state });
    }
    Ok(None)
}

fn set_offer<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    kind_: u8,
    settings: Option<u8>,
) -> Result<Option<Tid>> {
    get_token(l, token)?;
    require(kind_ != kind::PENDING, Error::ReservedType)?;
    if let Some(settings) = settings {
        require(settings & !setting::ALL == 0, Error::BadSettings)?;
        // Third-party deposits mean something only where deposits land.
        require(
            settings & setting::THIRD_PARTY == 0 || settings & setting::AUTO_DEPOSIT != 0,
            Error::BadSettings,
        )?;
    }
    let mut w = Work::new(l, token);
    if w.peek(sender).offer(kind_) != settings {
        let offers = &mut w.record(sender).offers;
        offers.retain(|o| o.kind != kind_);
        if let Some(settings) = settings {
            require(offers.len() < MAX_INLINE, Error::TooManyOffers)?;
            offers.push(Offer { kind: kind_, settings });
        }
        w.finish();
        l.emit(Audience::Public, Event::OfferSet { trustee: sender, token, kind: kind_, settings });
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
    require_owner(l, &t, sender)?;
    require(index < 8 && (1u8 << index) & token_flag::ALL != 0, Error::BadFlag)?;
    let bit = 1u8 << index;
    let flags = if enabled { t.flags | bit } else { t.flags & !bit };
    require(t.flags & !flags & token_flag::ONE_WAY == 0, Error::OneWayFlag)?;
    if flags != t.flags {
        t.flags = flags;
        l.set_token(&t);
        l.emit(Audience::Public, Event::TokenFlagsSet { token, flags });
    }
    Ok(None)
}

fn set_icon<L: Ledger>(l: &mut L, sender: Account, token: Tid, hash: &Hash, kind: IconType) -> Result<Option<Tid>> {
    let t = get_token(l, token)?;
    require_owner(l, &t, sender)?;
    let size = l.file_size(hash).ok_or(Error::IconMissing)?;
    require(size <= MAX_ICON_SIZE, Error::IconTooLarge)?;
    l.link_icon(token, kind, hash);
    l.set_icon(token, Some(*hash));
    l.emit(Audience::Public, Event::IconSet { token, hash: *hash });
    Ok(None)
}

fn remove_icon<L: Ledger>(l: &mut L, sender: Account, token: Tid) -> Result<Option<Tid>> {
    let t = get_token(l, token)?;
    require_owner(l, &t, sender)?;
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
