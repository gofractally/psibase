//! The bridge of gofractally/psibase#2449 (`doc/src/services/bridge.md`):
//! its rules, written against a trait so that the same code runs on chain
//! and in native tests over the real token rule (`tokens-core`'s model).
//!
//! A token lives on its home chain. Sent to another chain it is LOCKED at
//! home, in a vault, and a WRAPPED token of equal amount is given out
//! there. Sent back, the wrapped token is TAKEN BACK by the bridge and the
//! original is released.
//!
//! The bridge keeps NO amount. What is locked is what the token ledger has
//! at the vault's address; what was taken back is at the pool's address;
//! the wrapped supply is the wrapped token's own totals less the pool.
//!
//! ONE CHANNEL A CHAIN. The bridge accepts a message only on the channel
//! this chain's producers endorsed for the chain it is from (there is at
//! most one, for good), and sends to a chain only if there is one.
//!
//! RECEIVE IS TOTAL. `relay` calls nobody: a proven message waits in
//! relay's inbox, which has a limit, and the bridge takes it in
//! [`receive`], which anyone may call. A row the bridge left there would
//! in time stop every other, so `receive` ends WITHOUT FAILING for every
//! row it takes: the message is applied, sent back, held in the bridge's
//! own table, or dropped. A refusal by the token ledger would end the
//! transaction and put the row back, so everything is DECIDED BY READS
//! ([`judge`]) before anything is moved.
//!
//! THE INVARIANT, for a home token and one foreign chain B:
//!
//! > vault for B = wrapped supply on B + on its way to B + on its way from B
//!
//! where a message is on its way from when it is sent until it is applied,
//! sent back or dropped: one that waits in relay's inbox, and one the
//! bridge holds, are on their way. `model` (tests) holds it after every
//! step of long random runs.

#[cfg(test)]
mod model;
pub mod payload;
#[cfg(test)]
mod tests;

pub use payload::{BridgePayload, Lock, Return, TokenRef};
pub use tokens_core::ledger::Addr;
pub use tokens_core::{Account, Amount, Tid};

/// A chain's identity: the id of its first block.
pub type ChainId = [u8; 32];
/// A relay channel: this chain's registration of another chain, named by
/// that chain's id and the producers the registration started from.
pub type ChannelId = [u8; 32];

/// DEPOSIT `{bridge, account, 16}`: tokens an account has put in before
/// it sends them, and tokens that have arrived for it before it takes
/// them. The account moves them in and out; so does the bridge, which
/// takes from it only in that account's own `send`.
pub const KIND_DEPOSIT: u8 = tokens_core::kind::FIRST_FREE;
/// VAULT `{bridge, bridge, 17, chain}`: on a token's home chain, what is
/// locked for one foreign chain. Only the bridge moves it, and only on a
/// `Return` proven on that chain's endorsed channel.
pub const KIND_VAULT: u8 = tokens_core::kind::FIRST_FREE + 1;
/// POOL `{bridge, bridge, 18}`: on a foreign chain, the wrapped tokens
/// the bridge took back when they were sent home. An arriving `Lock` is
/// paid from it first, and only what it lacks is minted.
///
/// NOT BURNED, because a token's issued total only ever grows in the
/// token ledger: burning on every send home and minting on every arrival
/// would use the wrapped token's issuance up for good, and after enough
/// round trips no `Lock` of that token could be received. With the pool,
/// issued = what circulates + the pool, which never exceeds the most that
/// circulated at once, and that the vault at home bounds by the
/// original's supply.
pub const KIND_POOL: u8 = tokens_core::kind::FIRST_FREE + 2;
/// A deposit's terms, which the bridge offers for every token it takes.
pub const TERMS_DEPOSIT: u8 = tokens_core::terms::TRUSTEE_WITHDRAWS | tokens_core::terms::BENEFICIARY_WITHDRAWS;
/// A vault's terms, stated by the transfer that opens it.
pub const TERMS_VAULT: u8 = tokens_core::terms::TRUSTEE_WITHDRAWS;
/// The pool's, likewise.
pub const TERMS_POOL: u8 = tokens_core::terms::TRUSTEE_WITHDRAWS;

/// What a home token must have given up to be sent: its issuer can then
/// neither take what is in a vault nor cancel the issuance, either of
/// which would leave the wrapped supply with nothing behind it.
pub const HOME_TOKEN_MUST: u8 = tokens_core::token_flag::UNRECALLABLE | tokens_core::token_flag::UNCANCELLABLE;
/// What a wrapped token is created with: the bridge, its issuer, can
/// never take, freeze or cancel.
pub const WRAPPED_FLAGS: u8 =
    tokens_core::token_flag::UNRECALLABLE | tokens_core::token_flag::UNFREEZABLE | tokens_core::token_flag::UNCANCELLABLE;

/// The memos of the bridge's own transfers, for people.
pub mod memo {
    pub const LOCKED: &str = "locked: on its way to another chain";
    pub const TAKEN_BACK: &str = "wrapped token on its way home";
    pub const ARRIVED: &str = "arrived from another chain";
    pub const RELEASED: &str = "released: back from another chain";
}

pub fn deposit(bridge: Account, account: Account) -> Addr {
    Addr::escrow(bridge, account, KIND_DEPOSIT)
}

pub fn pool(bridge: Account) -> Addr {
    Addr::escrow(bridge, bridge, KIND_POOL)
}

/// The vault for one foreign chain: its tag is the first 16 bytes of the
/// chain's id.
pub fn vault(bridge: Account, chain: &ChainId) -> Addr {
    Addr::tagged(bridge, bridge, KIND_VAULT, vault_tag(chain))
}

pub fn vault_tag(chain: &ChainId) -> u128 {
    let mut first = [0u8; 16];
    first.copy_from_slice(&chain[..16]);
    u128::from_be_bytes(first)
}

/// A wrapped token's supply, as the invariant and the pages mean it: what
/// was issued, less what was retired, less what the bridge took back.
pub fn wrapped_supply(issued: Amount, retired: Amount, pool: Amount) -> Amount {
    issued.saturating_sub(retired).saturating_sub(pool)
}

/// A wrapped token: the local token that stands for a token of another chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wrapped {
    pub home_chain: ChainId,
    pub home_token: Tid,
    pub local: Tid,
}

/// What the bridge reads of a token's record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenInfo {
    pub precision: u8,
    pub flags: u8,
    pub max_issued: Amount,
    /// All that was ever minted: it only grows.
    pub issued: Amount,
    pub cancelled: bool,
}

/// What the token ledger has at an address the bridge is a party of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Look {
    pub amount: Amount,
    /// The token's issuer froze the address: nothing arrives, nothing leaves.
    pub frozen: bool,
}

/// A message relay hands over: what `relay.take` answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Received {
    pub from_chain: ChainId,
    pub from_service: Account,
    pub payload: Vec<u8>,
}

/// A message the bridge took from relay's inbox and could not apply yet:
/// its bytes as delivered, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub payload: Vec<u8>,
    /// A [`reason`] from `HELD_FIRST` up.
    pub reason: u8,
}

/// What became of a `receive`, or of an `apply`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing was taken: no such message waits for the bridge there (not
    /// delivered, taken already), or no channel is endorsed for that
    /// chain yet and the message is left where it is.
    Nothing = 0,
    /// Minted or released into the receiver's deposit.
    Applied = 1,
    /// Kept in the bridge's own table, with the reason; `apply` tries again.
    Held = 2,
    /// Thrown away, with the reason: it could never be valid.
    Dropped = 3,
    /// Its receiver is not an account here: the amount is on its way back
    /// to the account that sent it.
    SentBack = 4,
}

/// Why a message was dropped or is held. One number each, for the events
/// and the pages.
pub mod reason {
    // ---- dropped: it can never be valid, and an honest bridge never sends it ----
    /// Not from the `bridge` of the sending chain.
    pub const NOT_BRIDGE: u8 = 1;
    /// On a channel that is not the endorsed one of its chain.
    pub const WRONG_CHANNEL: u8 = 2;
    /// Not a `Lock` or a `Return`, though it says it is.
    pub const MALFORMED: u8 = 3;
    pub const ZERO_AMOUNT: u8 = 4;
    pub const NO_RECEIVER: u8 = 5;
    /// A `Lock` whose token's home is not the chain it came from.
    pub const LOCK_NOT_FROM_HOME: u8 = 6;
    /// A `Return` whose token's home is not this chain.
    pub const RETURN_NOT_HOME: u8 = 7;
    /// A `Return` that names a wrapped token of this chain, or no token.
    pub const NOT_A_HOME_TOKEN: u8 = 8;
    pub const BAD_PRECISION: u8 = 9;
    /// A `Lock` that would mint past the wrapped token's maximum.
    pub const PAST_MAXIMUM: u8 = 10;
    /// A chain whose id shares its vault's 16 bytes with another chain's.
    pub const VAULT_TAKEN: u8 = 11;

    // ---- held: it cannot be applied now ----
    pub const HELD_FIRST: u8 = 32;
    /// An alternative this version of the bridge cannot read.
    pub const UNKNOWN_ALTERNATIVE: u8 = 32;
    /// A `Return` for more than the vault for that chain holds: a fault
    /// of the other chain, or a false line.
    pub const VAULT_SHORT: u8 = 33;
    /// Its receiver is not an account here, and it names nobody to send
    /// it back to (an answer never does).
    pub const NO_WAY_BACK: u8 = 34;
    /// The token's issuer has frozen the vault or the receiver's deposit.
    pub const FROZEN: u8 = 35;
    /// Its receiver is not an account here. (Only where sending back is
    /// switched off: [`super::SENDS_BACK`].)
    pub const NO_ACCOUNT: u8 = 36;

    /// The reason in plain words.
    pub const fn words(reason: u8) -> &'static str {
        match reason {
            NOT_BRIDGE => "it is not from the bridge of the sending chain",
            WRONG_CHANNEL => "it came on a channel that is not the one this chain's producers endorsed for that chain",
            MALFORMED => "it is not a bridge message",
            ZERO_AMOUNT => "its amount is nothing",
            NO_RECEIVER => "it names no receiver",
            LOCK_NOT_FROM_HOME => "a token arrives only from its home chain",
            RETURN_NOT_HOME => "a wrapped token returns only to its home chain, and this is not it",
            NOT_A_HOME_TOKEN => "this chain is not the home of that token",
            BAD_PRECISION => "its token has more decimal places than a token can",
            PAST_MAXIMUM => "it is for more than the token can ever be issued",
            VAULT_TAKEN => "another chain already uses this vault",
            UNKNOWN_ALTERNATIVE => "this version of the bridge cannot read it",
            VAULT_SHORT => "the vault for that chain holds too little",
            NO_WAY_BACK => "its receiver is not an account here, and it cannot be sent back",
            FROZEN => "the token's issuer has frozen it",
            NO_ACCOUNT => "its receiver is not an account here",
            _ => "unknown",
        }
    }
}

/// WHETHER A TRANSFER WHOSE RECEIVER IS NOT AN ACCOUNT IS SENT BACK
/// (bridge.md BR-O8). The one switch: `false`, and such a message is held
/// (`reason::NO_ACCOUNT`) until an account of that name exists. See
/// [`no_account`], the one function that reads it.
pub const SENDS_BACK: bool = true;

/// How long the sending chain keeps the proof of an answer: the longest.
/// Whoever calls `receive` pays for it.
pub const ANSWER_DAYS: u16 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The token ledger refused: its own reason.
    Token(tokens_core::Error),
    ZeroAmount,
    NoReceiver,
    ThisChain,
    NoToken,
    Recallable,
    Cancellable,
    WrappedGoesHome,
    NoEndorsedChannel,
    VaultTaken,
    PayloadTooLong,
}

impl Error {
    /// The refusal in plain words.
    pub fn message(&self) -> String {
        match self {
            Error::Token(e) => e.message().into(),
            Error::ZeroAmount => "amount must be more than zero".into(),
            Error::NoReceiver => "name the account that is to receive".into(),
            Error::ThisChain => "that is this chain: name another chain".into(),
            Error::NoToken => "token not found".into(),
            Error::Recallable => {
                "only a token its issuer can no longer take back (unrecallable) can be sent to another chain".into()
            }
            Error::Cancellable => {
                "only a token its issuer can no longer cancel (uncancellable) can be sent to another chain".into()
            }
            Error::WrappedGoesHome => "a wrapped token can be sent only to its home chain".into(),
            Error::NoEndorsedChannel => {
                "this chain's producers have endorsed no channel to that chain, and bridge uses no other".into()
            }
            Error::VaultTaken => reason::words(reason::VAULT_TAKEN).into(),
            Error::PayloadTooLong => "the message is too long".into(),
        }
    }
}

pub type Result<T> = core::result::Result<T, Error>;

/// The bridge's own events, kept as history: what a page lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A message left: `locked` says whether a home token was locked (a
    /// `Lock`) or a wrapped one taken back (a `Return`). `token` is the
    /// local token.
    Sent { seq: u64, to_chain: ChainId, token: Tid, amount: Amount, sender: Account, receiver: Account, locked: bool },
    /// A message was applied: `minted` says whether a wrapped token was
    /// given out (a `Lock`) or a home token released (a `Return`).
    Arrived { from_chain: ChainId, token: Tid, amount: Amount, receiver: Account, minted: bool },
    /// The first `Lock` of a home token made its wrapped token.
    WrappedCreated { wrapped: Wrapped },
    /// A message was taken and is held, or is held for another reason now.
    Held { channel: ChannelId, seq: u64, reason: u8 },
    /// A message was taken and dropped.
    Dropped { channel: ChannelId, seq: u64, reason: u8 },
    /// A message's receiver is not an account here: its amount is on its
    /// way back to `receiver` on `to_chain`, as this chain's message `answer`.
    SentBack { channel: ChannelId, seq: u64, to_chain: ChainId, answer: u64, amount: Amount, receiver: Account },
}

/// What the rules need: the bridge's own rows, relay, the accounts
/// service, and the token ledger as the bridge's own account sees it.
pub trait Chain {
    /// The bridge's own account.
    fn bridge(&self) -> Account;

    // The bridge's own tables.
    fn wrapped(&self, home_chain: &ChainId, home_token: Tid) -> Option<Tid>;
    fn home(&self, local: Tid) -> Option<Wrapped>;
    fn put_wrapped(&mut self, wrapped: &Wrapped);
    /// The chain a vault's tag was first used for.
    fn vault_chain(&self, tag: u128) -> Option<ChainId>;
    fn set_vault_chain(&mut self, tag: u128, chain: &ChainId);
    fn held(&self, channel: &ChannelId, seq: u64) -> Option<Held>;
    /// Writes the row (a new one, or its reason changed).
    fn put_held(&mut self, channel: &ChannelId, seq: u64, held: &Held);
    fn remove_held(&mut self, channel: &ChannelId, seq: u64);
    fn emit(&mut self, event: Event);

    // Relay.
    fn chain_id(&mut self) -> ChainId;
    /// The channel this chain's producers endorsed for a chain: none,
    /// or one, which never changes.
    fn endorsed(&mut self, chain: &ChainId) -> Option<ChannelId>;
    /// The chain a channel is a registration of; none: no such channel.
    fn channel_chain(&mut self, channel: &ChannelId) -> Option<ChainId>;
    /// `relay.take`: the message that waits for the bridge on a channel,
    /// once. If the action fails after it, the message waits as before.
    fn take(&mut self, channel: &ChannelId, seq: u64) -> Option<Received>;
    /// Sends `payload` to the bridge of `to_chain`; the message's number.
    fn relay_send(&mut self, to_chain: &ChainId, payload: &[u8], days: u16) -> Result<u64>;

    /// Whether an account exists: the test the token ledger applies
    /// before it holds anything for one.
    fn account_exists(&mut self, account: Account) -> bool;

    // The token ledger, as the bridge.
    fn token(&mut self, token: Tid) -> Option<TokenInfo>;
    fn accept(&mut self, token: Tid) -> Result<()>;
    fn set_offer(&mut self, token: Tid, kind: u8, terms: u8) -> Result<()>;
    fn create(&mut self, precision: u8, max_issued: Amount, flags: u8) -> Result<Tid>;
    fn mint(&mut self, token: Tid, amount: Amount, memo: &str) -> Result<()>;
    /// What is at an address the bridge is a party of.
    fn look(&mut self, token: Tid, addr: &Addr) -> Result<Look>;
    /// `terms`: what the transfer expects of the destination, and what a
    /// row the bridge opens by it opens with; 0 states nothing.
    fn transfer(&mut self, token: Tid, from: &Addr, to: &Addr, amount: Amount, memo: &str, terms: u8) -> Result<()>;
}

fn require(ok: bool, error: Error) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(error)
    }
}

/// A token of this chain that may be locked: it exists, and its issuer
/// can neither take it back nor cancel it.
fn sendable_home_token<C: Chain>(c: &mut C, token: Tid) -> Result<TokenInfo> {
    let info = c.token(token).ok_or(Error::NoToken)?;
    require(!info.cancelled, Error::Token(tokens_core::Error::Cancelled))?;
    require(info.flags & tokens_core::token_flag::UNRECALLABLE != 0, Error::Recallable)?;
    require(info.flags & tokens_core::token_flag::UNCANCELLABLE != 0, Error::Cancellable)?;
    Ok(info)
}

/// OPENS A TOKEN OF THIS CHAIN TO DEPOSITS, by anyone, once: the bridge
/// accepts the token (a trustee holds only a token it accepted) and
/// offers deposits of it. Refused for a token that could not be sent.
/// Nothing for a wrapped token, whose deposits opened when it was made.
pub fn open<C: Chain>(c: &mut C, token: Tid) -> Result<()> {
    if c.home(token).is_some() {
        return Ok(());
    }
    sendable_home_token(c, token)?;
    c.accept(token)?;
    c.set_offer(token, KIND_DEPOSIT, TERMS_DEPOSIT)
}

/// SEND: locks a home token, or takes a wrapped one back, out of the
/// sender's deposit, and sends the message. Answers the message's number.
pub fn send<C: Chain>(c: &mut C, sender: Account, token: Tid, amount: Amount, to_chain: &ChainId, receiver: Account, days: u16) -> Result<u64> {
    require(amount > 0, Error::ZeroAmount)?;
    require(receiver != 0, Error::NoReceiver)?;
    let here = c.chain_id();
    require(*to_chain != here, Error::ThisChain)?;
    // ONLY TO A CHAIN WITH AN ENDORSED CHANNEL: what comes back from it is
    // accepted on that channel and no other.
    require(c.endorsed(to_chain).is_some(), Error::NoEndorsedChannel)?;
    let bridge = c.bridge();
    let from = deposit(bridge, sender);
    // THE SENDER TRAVELS WITH THE MESSAGE, so that it can be sent back if
    // its receiver turns out not to be an account there.
    let (payload, locked) = match c.home(token) {
        // A WRAPPED TOKEN GOES ONLY HOME: taken back here (into the pool,
        // not burned: `KIND_POOL`), released there.
        Some(wrapped) => {
            require(wrapped.home_chain == *to_chain, Error::WrappedGoesHome)?;
            c.transfer(token, &from, &pool(bridge), amount, memo::TAKEN_BACK, TERMS_POOL)?;
            let token = TokenRef { home: wrapped.home_chain, token: wrapped.home_token };
            (BridgePayload::Return(Return { token, amount, receiver, sender: Some(sender) }), false)
        }
        // A HOME TOKEN IS LOCKED in the vault for that chain.
        None => {
            let info = sendable_home_token(c, token)?;
            let tag = vault_tag(to_chain);
            match c.vault_chain(tag) {
                Some(used) => require(used == *to_chain, Error::VaultTaken)?,
                None => c.set_vault_chain(tag, to_chain),
            }
            c.transfer(token, &from, &vault(bridge, to_chain), amount, memo::LOCKED, TERMS_VAULT)?;
            let lock = Lock { token: TokenRef { home: here, token }, precision: info.precision, maxIssued: info.max_issued, amount, receiver, sender: Some(sender) };
            (BridgePayload::Lock(lock), true)
        }
    };
    let bytes = payload::pack(&payload).ok_or(Error::PayloadTooLong)?;
    let seq = c.relay_send(to_chain, &bytes, days)?;
    c.emit(Event::Sent { seq, to_chain: *to_chain, token, amount, sender, receiver, locked });
    Ok(seq)
}

/// What is to be done with a message: decided by reads alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// A `Lock`: into the receiver's deposit, `from_pool` out of the pool
    /// and `to_mint` minted; `local`: the wrapped token, if there is one yet.
    Mint { lock: Lock, local: Option<Tid>, from_pool: Amount, to_mint: Amount },
    /// A `Return`: out of the vault for the chain it came from, into the
    /// receiver's deposit.
    Release { token: Tid, amount: Amount, receiver: Account },
    /// Its receiver is not an account here: this answer is sent to the
    /// chain it came from. Nothing is minted and nothing released.
    SendBack { answer: BridgePayload, amount: Amount, receiver: Account },
    Hold(u8),
    Drop(u8),
}

/// A RECEIVER THAT IS NOT AN ACCOUNT HERE (bridge.md BR-O8, BR-O10). The
/// one place that decides it. `sender`: who sent the message, if it says
/// (an answer does not, so it is never answered in turn); `answer`: what
/// would be sent back to them.
fn no_account(sender: Option<Account>, answer: impl FnOnce(Account) -> BridgePayload, amount: Amount) -> Verdict {
    if !SENDS_BACK {
        return Verdict::Hold(reason::NO_ACCOUNT);
    }
    match sender {
        Some(sender) if sender != 0 => Verdict::SendBack { answer: answer(sender), amount, receiver: sender },
        _ => Verdict::Hold(reason::NO_WAY_BACK),
    }
}

/// JUDGES A MESSAGE from the bridge of `from_chain`, proven on that
/// chain's endorsed channel. READS ONLY: whatever it answers, nothing has
/// moved; and what it answers as `Mint` or `Release` the token ledger
/// will not refuse. The order is bridge.md's.
pub fn judge<C: Chain>(c: &mut C, from_chain: &ChainId, payload: &[u8]) -> Result<Verdict> {
    let here = c.chain_id();
    let bridge = c.bridge();
    let message = match payload::unpack(payload) {
        Some(message) => message,
        // An alternative this version does not know is kept for the one
        // that does; bytes that claim to be a `Lock` or a `Return` and
        // are not can never be one.
        None => {
            return Ok(match payload.first() {
                Some(alternative) if *alternative >= payload::ALTERNATIVES && payload.len() <= payload::MAX_PAYLOAD => Verdict::Hold(reason::UNKNOWN_ALTERNATIVE),
                _ => Verdict::Drop(reason::MALFORMED),
            })
        }
    };
    let (amount, receiver) = match &message {
        BridgePayload::Lock(m) => (m.amount, m.receiver),
        BridgePayload::Return(m) => (m.amount, m.receiver),
    };
    if amount == 0 {
        return Ok(Verdict::Drop(reason::ZERO_AMOUNT));
    }
    if receiver == 0 {
        return Ok(Verdict::Drop(reason::NO_RECEIVER));
    }
    match message {
        BridgePayload::Lock(lock) => {
            // ONLY FROM THE TOKEN'S HOME CHAIN: one wrapped form per chain.
            if lock.token.home != *from_chain || *from_chain == here {
                return Ok(Verdict::Drop(reason::LOCK_NOT_FROM_HOME));
            }
            if lock.precision > tokens_core::MAX_PRECISION {
                return Ok(Verdict::Drop(reason::BAD_PRECISION));
            }
            // What the pool has is given out first; the rest is minted,
            // and must fit under the wrapped token's maximum.
            let local = c.wrapped(from_chain, lock.token.token);
            let (from_pool, room) = match local {
                Some(local) => {
                    let Some(info) = c.token(local) else { return Ok(Verdict::Drop(reason::PAST_MAXIMUM)) };
                    (c.look(local, &pool(bridge))?.amount.min(amount), info.max_issued.saturating_sub(info.issued))
                }
                None => (0, lock.maxIssued),
            };
            let to_mint = amount - from_pool;
            if to_mint > room {
                return Ok(Verdict::Drop(reason::PAST_MAXIMUM));
            }
            if !c.account_exists(receiver) {
                let token = lock.token;
                return Ok(no_account(lock.sender, |sender| BridgePayload::Return(Return { token, amount, receiver: sender, sender: None }), amount));
            }
            // (A wrapped token cannot be frozen: `WRAPPED_FLAGS`.)
            Ok(Verdict::Mint { lock, local, from_pool, to_mint })
        }
        BridgePayload::Return(ret) => {
            // ONLY ON THE TOKEN'S HOME CHAIN, and only for a token that
            // is this chain's own.
            if ret.token.home != here {
                return Ok(Verdict::Drop(reason::RETURN_NOT_HOME));
            }
            let token = ret.token.token;
            let Some(info) = c.token(token) else { return Ok(Verdict::Drop(reason::NOT_A_HOME_TOKEN)) };
            if c.home(token).is_some() {
                return Ok(Verdict::Drop(reason::NOT_A_HOME_TOKEN));
            }
            // PAID FROM THE VAULT FOR THE CHAIN IT CAME FROM and from no
            // other: a faulty chain takes at most what was sent to it.
            match c.vault_chain(vault_tag(from_chain)) {
                Some(used) if used != *from_chain => return Ok(Verdict::Drop(reason::VAULT_TAKEN)),
                // Nothing was ever locked for that chain.
                None => return Ok(Verdict::Hold(reason::VAULT_SHORT)),
                Some(_) => {}
            }
            let locked = c.look(token, &vault(bridge, from_chain))?;
            if locked.amount < amount {
                return Ok(Verdict::Hold(reason::VAULT_SHORT));
            }
            if !c.account_exists(receiver) {
                // The amount stays in the vault; a `Lock` of it goes back.
                let lock = move |sender| BridgePayload::Lock(Lock { token: ret.token, precision: info.precision, maxIssued: info.max_issued, amount, receiver: sender, sender: None });
                return Ok(no_account(ret.sender, lock, amount));
            }
            if locked.frozen || c.look(token, &deposit(bridge, receiver))?.frozen {
                return Ok(Verdict::Hold(reason::FROZEN));
            }
            Ok(Verdict::Release { token, amount, receiver })
        }
    }
}

/// Does what [`judge`] decided for message `seq` of `channel`. `held`:
/// the message is in the bridge's table already (an `apply`), with this reason.
fn carry_out<C: Chain>(c: &mut C, channel: &ChannelId, seq: u64, from_chain: &ChainId, payload: &[u8], verdict: Verdict, held: Option<u8>) -> Result<Outcome> {
    let bridge = c.bridge();
    // (Whatever becomes of it, a row that is not held again goes.)
    let was_held = held.is_some();
    let outcome = match verdict {
        Verdict::Hold(reason) => {
            if held != Some(reason) {
                c.put_held(channel, seq, &Held { payload: payload.to_vec(), reason });
                c.emit(Event::Held { channel: *channel, seq, reason });
            }
            return Ok(Outcome::Held);
        }
        Verdict::Drop(reason) => {
            c.emit(Event::Dropped { channel: *channel, seq, reason });
            Outcome::Dropped
        }
        Verdict::SendBack { answer, amount, receiver } => {
            let bytes = payload::pack(&answer).ok_or(Error::PayloadTooLong)?;
            let answer = c.relay_send(from_chain, &bytes, ANSWER_DAYS)?;
            c.emit(Event::SentBack { channel: *channel, seq, to_chain: *from_chain, answer, amount, receiver });
            Outcome::SentBack
        }
        Verdict::Mint { lock, local, from_pool, to_mint } => {
            let local = match local {
                Some(local) => local,
                None => {
                    // The precision and the most that may be issued are
                    // the original's.
                    let local = c.create(lock.precision, lock.maxIssued, WRAPPED_FLAGS)?;
                    c.set_offer(local, KIND_DEPOSIT, TERMS_DEPOSIT)?;
                    let wrapped = Wrapped { home_chain: lock.token.home, home_token: lock.token.token, local };
                    c.put_wrapped(&wrapped);
                    c.emit(Event::WrappedCreated { wrapped });
                    local
                }
            };
            let to = deposit(bridge, lock.receiver);
            if from_pool > 0 {
                c.transfer(local, &pool(bridge), &to, from_pool, memo::ARRIVED, 0)?;
            }
            if to_mint > 0 {
                c.mint(local, to_mint, memo::ARRIVED)?;
                c.transfer(local, &Addr::own(bridge), &to, to_mint, memo::ARRIVED, 0)?;
            }
            c.emit(Event::Arrived { from_chain: *from_chain, token: local, amount: lock.amount, receiver: lock.receiver, minted: true });
            Outcome::Applied
        }
        Verdict::Release { token, amount, receiver } => {
            c.transfer(token, &vault(bridge, from_chain), &deposit(bridge, receiver), amount, memo::RELEASED, 0)?;
            c.emit(Event::Arrived { from_chain: *from_chain, token, amount, receiver, minted: false });
            Outcome::Applied
        }
    };
    if was_held {
        c.remove_held(channel, seq);
    }
    Ok(outcome)
}

/// RECEIVE: takes message `seq` that waits for the bridge on `channel`
/// and deals with it. ANYONE may call, any number of times; what it does
/// depends only on what relay hands over. It ends without failing for
/// every row it takes (see the head of this file).
///
/// A message on a channel of a chain for which NO channel is endorsed yet
/// is NOT taken: it may become valid when the producers endorse, and it
/// fills only that channel's own inbox, which holds back nothing the
/// bridge accepts.
pub fn receive<C: Chain>(c: &mut C, channel: &ChannelId, seq: u64) -> Result<Outcome> {
    let Some(chain) = c.channel_chain(channel) else { return Ok(Outcome::Nothing) };
    let Some(accepted) = c.endorsed(&chain) else { return Ok(Outcome::Nothing) };
    let Some(message) = c.take(channel, seq) else { return Ok(Outcome::Nothing) };
    // Another channel of that chain is the endorsed one, for good: what
    // came on this one can never be valid.
    if accepted != *channel || message.from_chain != chain {
        c.emit(Event::Dropped { channel: *channel, seq, reason: reason::WRONG_CHANNEL });
        return Ok(Outcome::Dropped);
    }
    // Any other service of the sending chain could otherwise mint.
    if message.from_service != c.bridge() {
        c.emit(Event::Dropped { channel: *channel, seq, reason: reason::NOT_BRIDGE });
        return Ok(Outcome::Dropped);
    }
    let verdict = judge(c, &chain, &message.payload)?;
    carry_out(c, channel, seq, &chain, &message.payload, verdict, None)
}

/// APPLY: tries a held message again, by the same rules. ANYONE may call.
/// It is applied, sent back or dropped if the reason is gone, and stays
/// held if not. `Nothing`: no such message is held.
pub fn apply<C: Chain>(c: &mut C, channel: &ChannelId, seq: u64) -> Result<Outcome> {
    let Some(held) = c.held(channel, seq) else { return Ok(Outcome::Nothing) };
    // (A held message came on the endorsed channel of its chain, from its
    // bridge: neither changes.)
    let Some(chain) = c.channel_chain(channel) else { return Ok(Outcome::Held) };
    let verdict = judge(c, &chain, &held.payload)?;
    carry_out(c, channel, seq, &chain, &held.payload, verdict, Some(held.reason))
}
