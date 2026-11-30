//! Every change to the ledger. `execute` is the whole contract: the chain
//! service unpacks an action and calls it, and so do the tests.
//!
//! Order inside an action: check what needs no balance, ask the token's
//! policy, then read, change and report. Nothing read before the policy
//! is asked is used after it, because a policy may itself act on the
//! ledger while it is being asked.

use crate::events::{Audience, Event, Source};
use crate::ledger::{HookCall, HookResult, IconType, Ledger, Token};
use crate::{hook, token_flag, user_flag, Account, Amount, Error, Hash, Result, Tid};
use crate::{MAX_ICON_SIZE, MAX_MEMO, MAX_PRECISION};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// A new token, owned by the sender. Gives its number.
    Create { precision: u8, max_issued: Amount },
    /// The owner makes new tokens, into its own balance.
    Mint { token: Tid, amount: Amount, memo: String },
    /// The sender destroys tokens of its own.
    Burn { token: Tid, amount: Amount, memo: String },
    /// The owner destroys tokens someone else holds, unless the token is
    /// unrecallable.
    Recall { token: Tid, from: Account, source: Source, amount: Amount, memo: String },
    /// Sends tokens to `to`. They wait to be accepted, unless `to` has
    /// asked for credits to arrive directly.
    Credit { token: Tid, to: Account, amount: Amount, memo: String },
    /// Takes back up to `amount` of what the sender credited to `to` and
    /// is still waiting.
    Uncredit { token: Tid, to: Account, amount: Amount, memo: String },
    /// Accepts `amount` of what `from` credited to the sender.
    Debit { token: Tid, from: Account, amount: Amount, memo: String },
    /// Sends back everything `from` credited to the sender and is still
    /// waiting.
    Reject { token: Tid, from: Account, memo: String },
    /// The sender, as a custodian, sets `amount` of its own balance aside
    /// as held for `account`: a deposit that the token service, not the
    /// custodian's own tables, records as owed to that account.
    Hold { token: Tid, account: Account, amount: Amount },
    /// The sender takes `amount` of what it holds for `account` back into
    /// its own balance, to send it on or because it was spent.
    Release { token: Tid, account: Account, amount: Amount },
    /// Credits of this token to the sender arrive directly from now on,
    /// or wait to be accepted again. There is no such setting for all
    /// tokens: accepting a token is agreeing to its terms.
    SetAutoAccept { token: Tid, enabled: bool },
    /// The sender's emptied balances keep their rows: of every token
    /// (`token` 0), or of one, which then goes by its own setting.
    SetKeepZero { token: Tid, enabled: bool },
    /// Removes the sender's settings for one token.
    DelBalConf { token: Tid },
    /// One of a token's `token_flag` settings, by bit number. Owner only.
    SetTokenConf { token: Tid, index: u8, enabled: bool },
    /// The token's icon: a file already stored, by its hash. Owner only.
    SetIcon { token: Tid, hash: Hash, kind: IconType },
    RemoveIcon { token: Tid },
    /// The token the network charges in. The service itself, once.
    SetSysToken { token: Tid },
    /// The service asked before this token's actions; 0 for none. Owner
    /// only, until the policy is locked.
    SetPolicy { token: Tid, policy: Account },
    /// For a token's overriding policy only: move, make and destroy
    /// balances of that token.
    PolicyMove { token: Tid, from: Account, to: Account, amount: Amount, memo: String },
    PolicyMint { token: Tid, to: Account, amount: Amount, memo: String },
    PolicyBurn { token: Tid, from: Account, amount: Amount, memo: String },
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
        Action::Recall { token, from, source, amount, memo } => {
            recall(l, sender, *token, *from, source, *amount, memo)
        }
        Action::Credit { token, to, amount, memo } => credit(l, sender, *token, *to, *amount, memo),
        Action::Uncredit { token, to, amount, memo } => {
            uncredit(l, sender, *token, *to, *amount, memo)
        }
        Action::Debit { token, from, amount, memo } => debit(l, sender, *token, *from, *amount, memo),
        Action::Reject { token, from, memo } => reject(l, sender, *token, *from, memo),
        Action::Hold { token, account, amount } => hold(l, sender, *token, *account, *amount),
        Action::Release { token, account, amount } => release(l, sender, *token, *account, *amount),
        Action::SetAutoAccept { token, enabled } => {
            // Only for a token whose terms the sender has agreed to.
            // Turning it off needs nothing.
            if *enabled {
                get_token(l, *token)?;
                require(l.agreed(sender, *token), Error::NotAgreed)?;
            }
            set_bal_flag(l, sender, *token, user_flag::AUTO_DEBIT, *enabled)
        }
        Action::SetKeepZero { token: 0, enabled } => set_keep_zero(l, sender, *enabled),
        Action::SetKeepZero { token, enabled } => {
            set_bal_flag(l, sender, *token, user_flag::KEEP_ZERO, *enabled)
        }
        Action::DelBalConf { token } => del_bal_conf(l, sender, *token),
        Action::SetTokenConf { token, index, enabled } => {
            set_token_conf(l, sender, *token, *index, *enabled)
        }
        Action::SetIcon { token, hash, kind } => set_icon(l, sender, *token, hash, *kind),
        Action::RemoveIcon { token } => remove_icon(l, sender, *token),
        Action::SetSysToken { token } => set_sys_token(l, service, sender, *token),
        Action::SetPolicy { token, policy } => set_policy(l, sender, *token, *policy),
        Action::PolicyMove { token, from, to, amount, memo } => {
            policy_move(l, sender, *token, *from, *to, *amount, memo)
        }
        Action::PolicyMint { token, to, amount, memo } => {
            policy_mint(l, sender, *token, *to, *amount, memo)
        }
        Action::PolicyBurn { token, from, amount, memo } => {
            policy_burn(l, sender, *token, *from, *amount, memo)
        }
    }
}

// ---- helpers ----

fn get_token<L: Ledger>(l: &L, id: Tid) -> Result<Token> {
    l.token(id).ok_or(Error::TokenNotFound)
}

fn require(ok: bool, error: Error) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(error)
    }
}

fn check_memo(memo: &str) -> Result<()> {
    require(memo.len() <= MAX_MEMO, Error::MemoTooLong)
}

fn is_owner<L: Ledger>(l: &L, token: &Token, account: Account) -> bool {
    l.nft_owner(token.nft) == Some(account)
}

fn require_owner<L: Ledger>(l: &L, token: &Token, account: Account) -> Result<()> {
    require(is_owner(l, token, account), Error::NotOwner)
}

/// Whether an emptied balance of this token keeps its row: the account's
/// setting for the token if it has one, otherwise its general one.
fn keeps_zero<L: Ledger>(l: &L, account: Account, token: Tid) -> bool {
    let flags = match l.bal_flags(account, token) {
        Some(flags) => flags,
        None => l.user_flags(account),
    };
    flags & user_flag::KEEP_ZERO != 0
}

/// Records, once, that the account agreed to the token's terms. Its own
/// act does this: accepting the token, or making it.
fn agree<L: Ledger>(l: &mut L, account: Account, token: Tid) {
    if !l.agreed(account, token) {
        l.set_agreed(account, token);
        l.emit(Audience::of(&[account]), Event::Agreed { account, token });
    }
}

/// Whether the account has said that credits of this token are to arrive
/// directly. There is no such setting for all tokens, and it can only be
/// set for a token the account has agreed to, so this need not ask.
fn auto_accepts<L: Ledger>(l: &L, account: Account, token: Tid) -> bool {
    l.bal_flags(account, token).is_some_and(|flags| flags & user_flag::AUTO_DEBIT != 0)
}

/// `amount` has left `from`'s balance for `to`. Nothing lands in an
/// account's balance without that account's act or its standing consent:
/// unless `direct`, it waits as pending until `to` accepts it, `from`
/// takes it back, or `to` sends it back.
fn deliver<L: Ledger>(
    l: &mut L,
    token: Tid,
    from: Account,
    to: Account,
    amount: Amount,
    memo: &str,
    direct: bool,
) -> Result<()> {
    if direct {
        add_balance(l, to, token, amount)?;
        l.emit(
            Audience::of(&[from, to]),
            Event::Transferred { token, from, to, amount, memo: memo.into() },
        );
    } else {
        let now = l.pending(from, to, token).checked_add(amount).ok_or(Error::Overflow)?;
        l.set_pending(from, to, token, now);
        l.emit(
            Audience::of(&[from, to]),
            Event::Credited { token, creditor: from, debitor: to, amount, memo: memo.into() },
        );
    }
    Ok(())
}

fn add_balance<L: Ledger>(l: &mut L, account: Account, token: Tid, amount: Amount) -> Result<()> {
    let now = l.balance(account, token).unwrap_or(0).checked_add(amount).ok_or(Error::Overflow)?;
    l.set_balance(account, token, Some(now));
    Ok(())
}

fn sub_balance<L: Ledger>(l: &mut L, account: Account, token: Tid, amount: Amount) -> Result<()> {
    let now = l.balance(account, token).unwrap_or(0).checked_sub(amount).ok_or(Error::Insufficient)?;
    if now == 0 && !keeps_zero(l, account, token) {
        l.set_balance(account, token, None);
    } else {
        l.set_balance(account, token, Some(now));
    }
    Ok(())
}

/// Asks the token's policy about an action, if it wants to be asked.
/// `Ok(true)`: carry on. `Ok(false)`: the policy has dealt with it.
/// An action the policy itself sends is never asked about, which is what
/// lets a policy act from inside its own answer and what ends recursion.
fn ask<L: Ledger>(
    l: &mut L,
    token: &Token,
    bit: u32,
    sender: Account,
    other: Account,
    amount: Amount,
    text: &str,
) -> Result<bool> {
    if token.policy == 0 || token.hooks & bit == 0 || sender == token.policy {
        return Ok(true);
    }
    let call = HookCall { hook: bit, token: token.id, sender, other, amount, text: text.into() };
    match l.call_policy(token.policy, &call) {
        HookResult::Continue => Ok(true),
        HookResult::Abort => Err(Error::PolicyRefused),
        HookResult::Skip => {
            require(token.hooks & hook::OVERRIDE != 0, Error::PolicyMayNotSkip)?;
            Ok(false)
        }
    }
}

fn emit_supply<L: Ledger>(l: &mut L, token: &Token) {
    l.emit(
        Audience::Public,
        Event::Supply { token: token.id, issued: token.issued, burned: token.burned },
    );
}

fn issue<L: Ledger>(l: &mut L, token: Tid, to: Account, amount: Amount, memo: &str) -> Result<()> {
    let mut t = get_token(l, token)?;
    t.issued = t.issued.checked_add(amount).ok_or(Error::SupplyExceeded)?;
    require(t.issued <= t.max_issued, Error::SupplyExceeded)?;
    l.set_token(&t);
    // Whoever makes a token's supply is bound by its terms.
    agree(l, to, token);
    add_balance(l, to, token, amount)?;
    l.emit(Audience::of(&[to]), Event::Minted { token, to, amount, memo: memo.into() });
    emit_supply(l, &t);
    Ok(())
}

fn destroyed<L: Ledger>(l: &mut L, token: Tid, amount: Amount) -> Result<Token> {
    let mut t = get_token(l, token)?;
    t.burned = t.burned.checked_add(amount).ok_or(Error::Overflow)?;
    l.set_token(&t);
    Ok(t)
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
    let id = config.last_token.checked_add(1).ok_or(Error::TooManyTokens)?;
    config.last_token = id;
    l.set_config(&config);
    let nft = l.nft_mint();
    l.set_token(&Token {
        id,
        precision,
        flags: 0,
        nft,
        issued: 0,
        burned: 0,
        max_issued,
        policy: 0,
        hooks: 0,
    });
    if sender != service {
        l.nft_credit(nft, sender, id);
    }
    l.emit(Audience::Public, Event::TokenCreated { token: id, precision, max_issued, nft });
    Ok(id)
}

fn mint<L: Ledger>(l: &mut L, sender: Account, token: Tid, amount: Amount, memo: &str) -> Result<Option<Tid>> {
    let t = get_token(l, token)?;
    require_owner(l, &t, sender)?;
    require(amount > 0, Error::ZeroAmount)?;
    check_memo(memo)?;
    if ask(l, &t, hook::MINT, sender, 0, amount, memo)? {
        issue(l, token, sender, amount, memo)?;
    }
    Ok(None)
}

fn burn<L: Ledger>(l: &mut L, sender: Account, token: Tid, amount: Amount, memo: &str) -> Result<Option<Tid>> {
    let t = get_token(l, token)?;
    require(amount > 0, Error::ZeroAmount)?;
    check_memo(memo)?;
    if ask(l, &t, hook::BURN, sender, 0, amount, memo)? {
        sub_balance(l, sender, token, amount)?;
        let t = destroyed(l, token, amount)?;
        l.emit(
            Audience::of(&[sender]),
            Event::Burned { token, account: sender, amount, memo: memo.into() },
        );
        emit_supply(l, &t);
    }
    Ok(None)
}

fn recall<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    from: Account,
    source: &Source,
    amount: Amount,
    memo: &str,
) -> Result<Option<Tid>> {
    let t = get_token(l, token)?;
    require_owner(l, &t, sender)?;
    require(t.flags & token_flag::UNRECALLABLE == 0, Error::Unrecallable)?;
    require(amount > 0, Error::ZeroAmount)?;
    check_memo(memo)?;
    if !ask(l, &t, hook::RECALL, sender, from, amount, memo)? {
        return Ok(None);
    }
    let mut readers = vec![from, sender];
    match source {
        Source::Balance => sub_balance(l, from, token, amount)?,
        Source::Held(account) => {
            let now = l.held(from, *account, token).checked_sub(amount).ok_or(Error::Insufficient)?;
            l.set_held(from, *account, token, now);
            readers.push(*account);
        }
        Source::Pending(debitor) => {
            let now =
                l.pending(from, *debitor, token).checked_sub(amount).ok_or(Error::Insufficient)?;
            l.set_pending(from, *debitor, token, now);
            readers.push(*debitor);
        }
    }
    let t = destroyed(l, token, amount)?;
    l.emit(
        Audience::of(&readers),
        Event::Recalled { token, from, source: source.clone(), amount, memo: memo.into() },
    );
    emit_supply(l, &t);
    Ok(None)
}

// ---- transfers ----

fn credit<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    to: Account,
    amount: Amount,
    memo: &str,
) -> Result<Option<Tid>> {
    let t = get_token(l, token)?;
    require(sender != to, Error::SelfTransfer)?;
    require(amount > 0, Error::ZeroAmount)?;
    check_memo(memo)?;
    if !ask(l, &t, hook::CREDIT, sender, to, amount, memo)? {
        return Ok(None);
    }
    // The receiver's side of a direct transfer is a debit, so the policy
    // is asked about that too, before anything is changed. If it deals
    // with the debit itself, the credit stays pending.
    let direct = auto_accepts(l, to, token)
        && ask(l, &t, hook::DEBIT, to, sender, amount, memo)?;
    // The policy may have acted: start from what is stored now.
    let t = get_token(l, token)?;
    if t.flags & token_flag::UNTRANSFERABLE != 0 {
        require(is_owner(l, &t, sender), Error::Untransferable)?;
    }
    // An account that has never held or been offered this token might
    // not exist at all.
    if l.balance(to, token).is_none() && l.pending(sender, to, token) == 0 {
        require(l.account_exists(to), Error::NoSuchAccount)?;
    }
    sub_balance(l, sender, token, amount)?;
    deliver(l, token, sender, to, amount, memo, direct)?;
    Ok(None)
}

fn uncredit<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    to: Account,
    amount: Amount,
    memo: &str,
) -> Result<Option<Tid>> {
    let t = get_token(l, token)?;
    require(amount > 0, Error::ZeroAmount)?;
    check_memo(memo)?;
    if !ask(l, &t, hook::UNCREDIT, sender, to, amount, memo)? {
        return Ok(None);
    }
    let waiting = l.pending(sender, to, token);
    require(waiting > 0, Error::NothingPending)?;
    let amount = amount.min(waiting);
    l.set_pending(sender, to, token, waiting - amount);
    add_balance(l, sender, token, amount)?;
    l.emit(
        Audience::of(&[sender, to]),
        Event::Uncredited { token, creditor: sender, debitor: to, amount, memo: memo.into() },
    );
    Ok(None)
}

fn debit<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    from: Account,
    amount: Amount,
    memo: &str,
) -> Result<Option<Tid>> {
    let t = get_token(l, token)?;
    require(amount > 0, Error::ZeroAmount)?;
    check_memo(memo)?;
    // Accepting is the sender's act, whatever the policy then does with
    // it: the first time, it is also agreeing to the token's terms.
    agree(l, sender, token);
    if !ask(l, &t, hook::DEBIT, sender, from, amount, memo)? {
        return Ok(None);
    }
    let now = l.pending(from, sender, token).checked_sub(amount).ok_or(Error::Insufficient)?;
    l.set_pending(from, sender, token, now);
    add_balance(l, sender, token, amount)?;
    l.emit(
        Audience::of(&[from, sender]),
        Event::Debited { token, creditor: from, debitor: sender, amount, memo: memo.into() },
    );
    Ok(None)
}

fn reject<L: Ledger>(l: &mut L, sender: Account, token: Tid, from: Account, memo: &str) -> Result<Option<Tid>> {
    let t = get_token(l, token)?;
    check_memo(memo)?;
    // The policy is told there is something to reject before it is read,
    // so the amount it is given is 0; it can read the pending amount.
    if !ask(l, &t, hook::REJECT, sender, from, 0, memo)? {
        return Ok(None);
    }
    let amount = l.pending(from, sender, token);
    if amount == 0 {
        return Ok(None);
    }
    l.set_pending(from, sender, token, 0);
    add_balance(l, from, token, amount)?;
    l.emit(
        Audience::of(&[from, sender]),
        Event::Rejected { token, creditor: from, debitor: sender, amount, memo: memo.into() },
    );
    Ok(None)
}

// ---- custody ----

fn hold<L: Ledger>(l: &mut L, sender: Account, token: Tid, account: Account, amount: Amount) -> Result<Option<Tid>> {
    let t = get_token(l, token)?;
    require(sender != account, Error::SelfTransfer)?;
    require(amount > 0, Error::ZeroAmount)?;
    if !ask(l, &t, hook::HOLD, sender, account, amount, "")? {
        return Ok(None);
    }
    // Nothing is held for an account that does not exist.
    if l.held(sender, account, token) == 0 && l.balance(account, token).is_none() {
        require(l.account_exists(account), Error::NoSuchAccount)?;
    }
    sub_balance(l, sender, token, amount)?;
    let now = l.held(sender, account, token).checked_add(amount).ok_or(Error::Overflow)?;
    l.set_held(sender, account, token, now);
    l.emit(
        Audience::of(&[sender, account]),
        Event::Held { token, custodian: sender, account, amount },
    );
    Ok(None)
}

fn release<L: Ledger>(l: &mut L, sender: Account, token: Tid, account: Account, amount: Amount) -> Result<Option<Tid>> {
    let t = get_token(l, token)?;
    require(amount > 0, Error::ZeroAmount)?;
    if !ask(l, &t, hook::RELEASE, sender, account, amount, "")? {
        return Ok(None);
    }
    let now = l.held(sender, account, token).checked_sub(amount).ok_or(Error::Insufficient)?;
    l.set_held(sender, account, token, now);
    add_balance(l, sender, token, amount)?;
    l.emit(
        Audience::of(&[sender, account]),
        Event::Released { token, custodian: sender, account, amount },
    );
    Ok(None)
}

// ---- settings ----

fn changed(flags: u8, index: u8, enabled: bool, all: u8) -> Result<u8> {
    let bit = 1u8.checked_shl(index as u32).filter(|bit| bit & all != 0).ok_or(Error::BadFlag)?;
    Ok(if enabled { flags | bit } else { flags & !bit })
}

fn with(flags: u8, bit: u8, enabled: bool) -> u8 {
    if enabled {
        flags | bit
    } else {
        flags & !bit
    }
}

fn set_keep_zero<L: Ledger>(l: &mut L, sender: Account, enabled: bool) -> Result<Option<Tid>> {
    let before = l.user_flags(sender);
    let flags = with(before, user_flag::KEEP_ZERO, enabled);
    if flags != before {
        l.set_user_flags(sender, flags);
        l.emit(Audience::of(&[sender]), Event::UserConfSet { account: sender, flags });
    }
    Ok(None)
}

fn set_bal_flag<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    bit: u8,
    enabled: bool,
) -> Result<Option<Tid>> {
    get_token(l, token)?;
    let before = l.bal_flags(sender, token);
    let flags = with(before.unwrap_or(0), bit, enabled);
    if before != Some(flags) {
        l.set_bal_flags(sender, token, Some(flags));
        l.emit(Audience::of(&[sender]), Event::BalConfSet { account: sender, token, flags });
    }
    Ok(None)
}

fn del_bal_conf<L: Ledger>(l: &mut L, sender: Account, token: Tid) -> Result<Option<Tid>> {
    require(l.bal_flags(sender, token).is_some(), Error::NoBalConf)?;
    l.set_bal_flags(sender, token, None);
    l.emit(Audience::of(&[sender]), Event::BalConfDeleted { account: sender, token });
    Ok(None)
}

fn set_token_conf<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    index: u8,
    enabled: bool,
) -> Result<Option<Tid>> {
    let mut t = get_token(l, token)?;
    require_owner(l, &t, sender)?;
    let flags = changed(t.flags, index, enabled, token_flag::ALL)?;
    require(t.flags & !flags & token_flag::ONE_WAY == 0, Error::OneWayFlag)?;
    // A policy that may move any balance makes "unrecallable" untrue.
    require(
        flags & token_flag::UNRECALLABLE == 0 || t.hooks & hook::OVERRIDE == 0,
        Error::OverrideNeedsRecallable,
    )?;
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

fn set_sys_token<L: Ledger>(l: &mut L, service: Account, sender: Account, token: Tid) -> Result<Option<Tid>> {
    require(sender == service, Error::Unauthorized)?;
    get_token(l, token)?;
    let mut config = l.config();
    require(config.sys_token == 0, Error::SysTokenSet)?;
    config.sys_token = token;
    l.set_config(&config);
    l.emit(Audience::Public, Event::SysTokenSet { token });
    Ok(None)
}

// ---- policies ----

fn set_policy<L: Ledger>(l: &mut L, sender: Account, token: Tid, policy: Account) -> Result<Option<Tid>> {
    let t = get_token(l, token)?;
    require_owner(l, &t, sender)?;
    require(t.flags & token_flag::POLICY_LOCKED == 0, Error::PolicyLocked)?;
    let hooks = if policy == 0 {
        0
    } else {
        require(l.account_exists(policy), Error::NoSuchAccount)?;
        // The policy's author says which actions it must be asked about,
        // so an owner cannot attach a policy with its checks left out.
        l.policy_hooks(policy, token)
    };
    require(hooks & !hook::ALL == 0, Error::BadHooks)?;
    // Asking the policy was a call into other code: read the token again.
    let mut t = get_token(l, token)?;
    require(
        hooks & hook::OVERRIDE == 0 || t.flags & token_flag::UNRECALLABLE == 0,
        Error::OverrideNeedsRecallable,
    )?;
    t.policy = policy;
    t.hooks = hooks;
    l.set_token(&t);
    l.emit(Audience::Public, Event::TokenPolicySet { token, policy, hooks });
    Ok(None)
}

fn require_policy<L: Ledger>(l: &L, sender: Account, token: Tid) -> Result<()> {
    let t = get_token(l, token)?;
    require(
        t.policy != 0 && t.policy == sender && t.hooks & hook::OVERRIDE != 0,
        Error::NotPolicy,
    )
}

fn policy_move<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    from: Account,
    to: Account,
    amount: Amount,
    memo: &str,
) -> Result<Option<Tid>> {
    require_policy(l, sender, token)?;
    require(from != to, Error::SelfTransfer)?;
    require(amount > 0, Error::ZeroAmount)?;
    check_memo(memo)?;
    if l.balance(to, token).is_none() {
        require(l.account_exists(to), Error::NoSuchAccount)?;
    }
    sub_balance(l, from, token, amount)?;
    // A policy decides what leaves `from`. It does not decide for `to`:
    // like any credit, this waits unless `to` accepts this token directly.
    let direct = auto_accepts(l, to, token);
    deliver(l, token, from, to, amount, memo, direct)?;
    Ok(None)
}

fn policy_mint<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    to: Account,
    amount: Amount,
    memo: &str,
) -> Result<Option<Tid>> {
    require_policy(l, sender, token)?;
    require(amount > 0, Error::ZeroAmount)?;
    check_memo(memo)?;
    if l.balance(to, token).is_none() {
        require(l.account_exists(to), Error::NoSuchAccount)?;
    }
    // New tokens are the policy's first, and from there offered to `to`
    // like any credit.
    issue(l, token, sender, amount, memo)?;
    if to != sender {
        sub_balance(l, sender, token, amount)?;
        let direct = auto_accepts(l, to, token);
        deliver(l, token, sender, to, amount, memo, direct)?;
    }
    Ok(None)
}

fn policy_burn<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    from: Account,
    amount: Amount,
    memo: &str,
) -> Result<Option<Tid>> {
    require_policy(l, sender, token)?;
    require(amount > 0, Error::ZeroAmount)?;
    check_memo(memo)?;
    sub_balance(l, from, token, amount)?;
    let t = destroyed(l, token, amount)?;
    l.emit(
        Audience::of(&[from]),
        Event::Burned { token, account: from, amount, memo: memo.into() },
    );
    emit_supply(l, &t);
    Ok(None)
}
