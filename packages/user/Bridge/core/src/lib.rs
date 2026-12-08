//! The bridge of gofractally/psibase#2449 (`doc/src/services/bridge.md`):
//! its rules, written against a trait so that the same code runs on chain
//! and in native tests over the real token rule (`tokens-core`'s model).
//!
//! A token lives on its home chain. Sent to another chain it is LOCKED at
//! home, in a vault, and a WRAPPED token of equal amount is minted there.
//! Sent back, the wrapped token is burned and the original is released.
//!
//! The bridge keeps NO amount. What is locked is what the token ledger has
//! at the vault's address; the wrapped supply is the wrapped token's own
//! totals. The only table is which local token stands for which home
//! token.
//!
//! ONE CHANNEL A CHAIN. The relay records a delivery per channel, so a
//! message proven on two channels of one chain reaches `on_message` once
//! on each. The bridge accepts a message only on the channel this chain's
//! producers endorsed for the chain it is from (there is at most one, for
//! good), and sends to a chain only if there is one.
//!
//! THE INVARIANT, for a home token and one foreign chain B:
//!
//! > vault for B = wrapped supply on B + on its way to B + on its way from B
//!
//! `model` (tests) holds it after every step of long random runs.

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
/// A deposit's terms, which the bridge offers for every token it takes.
pub const TERMS_DEPOSIT: u8 = tokens_core::terms::TRUSTEE_WITHDRAWS | tokens_core::terms::BENEFICIARY_WITHDRAWS;
/// A vault's terms, stated by the transfer that opens it.
pub const TERMS_VAULT: u8 = tokens_core::terms::TRUSTEE_WITHDRAWS;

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
    pub const BURNED: &str = "wrapped token on its way home";
    pub const MINTED: &str = "arrived from its home chain";
    pub const ARRIVED: &str = "arrived from another chain";
    pub const RELEASED: &str = "released: back from another chain";
}

pub fn deposit(bridge: Account, account: Account) -> Addr {
    Addr::escrow(bridge, account, KIND_DEPOSIT)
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
    pub cancelled: bool,
}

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
    OnlyRelay,
    OnlyBridge,
    BadPayload,
    NotEndorsed,
    LockNotFromHome,
    ReturnNotHome,
    NotAHomeToken,
    VaultShort,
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
            Error::OnlyRelay => "only relay delivers a message to bridge".into(),
            Error::OnlyBridge => "a message is accepted only from the bridge of the sending chain".into(),
            Error::BadPayload => "this is not a bridge message".into(),
            Error::NotEndorsed => {
                "bridge accepts a message only on the channel this chain's producers endorsed for the chain it is from".into()
            }
            Error::LockNotFromHome => "a token arrives only from its home chain".into(),
            Error::ReturnNotHome => "a wrapped token returns only to its home chain, and this is not it".into(),
            Error::NotAHomeToken => "this chain is not the home of that token".into(),
            Error::VaultShort => "the vault for that chain holds too little".into(),
            Error::VaultTaken => "another chain already uses this vault".into(),
            Error::PayloadTooLong => "the message is too long".into(),
        }
    }
}

pub type Result<T> = core::result::Result<T, Error>;

/// The bridge's own events, kept as history: what a page lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A message left: `locked` says whether a home token was locked (a
    /// `Lock`) or a wrapped one burned (a `Return`). `token` is the local
    /// token.
    Sent { seq: u64, to_chain: ChainId, token: Tid, amount: Amount, sender: Account, receiver: Account, locked: bool },
    /// A message arrived: `minted` says whether a wrapped token was
    /// minted (a `Lock`) or a home token released (a `Return`).
    Arrived { from_chain: ChainId, token: Tid, amount: Amount, receiver: Account, minted: bool },
    /// The first `Lock` of a home token made its wrapped token.
    WrappedCreated { wrapped: Wrapped },
}

/// What the rules need: the bridge's own rows, the relay, and the token
/// ledger as the bridge's own account sees it.
pub trait Chain {
    /// The bridge's own account, and the relay's.
    fn bridge(&self) -> Account;
    fn relay(&self) -> Account;

    // The bridge's own tables.
    fn wrapped(&self, home_chain: &ChainId, home_token: Tid) -> Option<Tid>;
    fn home(&self, local: Tid) -> Option<Wrapped>;
    fn put_wrapped(&mut self, wrapped: &Wrapped);
    /// The chain a vault's tag was first used for.
    fn vault_chain(&self, tag: u128) -> Option<ChainId>;
    fn set_vault_chain(&mut self, tag: u128, chain: &ChainId);
    fn emit(&mut self, event: Event);

    // The relay.
    fn chain_id(&mut self) -> ChainId;
    /// The channel this chain's producers endorsed for a chain: none,
    /// or one, which never changes.
    fn endorsed(&mut self, chain: &ChainId) -> Option<ChannelId>;
    /// Sends `payload` to the bridge of `to_chain`; the message's number.
    fn relay_send(&mut self, to_chain: &ChainId, payload: &[u8], days: u16) -> Result<u64>;

    // The token ledger, as the bridge.
    fn token(&mut self, token: Tid) -> Option<TokenInfo>;
    fn accept(&mut self, token: Tid) -> Result<()>;
    fn set_offer(&mut self, token: Tid, kind: u8, terms: u8) -> Result<()>;
    fn create(&mut self, precision: u8, max_issued: Amount, flags: u8) -> Result<Tid>;
    fn mint(&mut self, token: Tid, amount: Amount, memo: &str) -> Result<()>;
    fn burn(&mut self, token: Tid, amount: Amount, memo: &str) -> Result<()>;
    /// The amount at an address the bridge is a party of.
    fn held(&mut self, token: Tid, addr: &Addr) -> Result<Amount>;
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

/// A token of this chain that may be locked: it exists, and its issuer can neither take it back nor cancel it.
fn sendable_home_token<C: Chain>(c: &mut C, token: Tid) -> Result<TokenInfo> {
    let info = c.token(token).ok_or(Error::NoToken)?;
    require(!info.cancelled, Error::Token(tokens_core::Error::Cancelled))?;
    require(info.flags & tokens_core::token_flag::UNRECALLABLE != 0, Error::Recallable)?;
    require(info.flags & tokens_core::token_flag::UNCANCELLABLE != 0, Error::Cancellable)?;
    Ok(info)
}

/// THE VAULT FOR A CHAIN, which no other chain shares. A vault's tag is
/// 16 bytes of a 32-byte chain id, and a chain id can be ground: the
/// bridge records the chain a tag was first used for and refuses any
/// other chain with the same 16 bytes. `open`: record it if it is new
/// (a send); otherwise an unused tag is `None` (nothing was ever locked
/// for that chain).
fn vault_of<C: Chain>(c: &mut C, chain: &ChainId, open: bool) -> Result<Option<Addr>> {
    let tag = vault_tag(chain);
    match c.vault_chain(tag) {
        Some(used) => require(used == *chain, Error::VaultTaken)?,
        None if open => c.set_vault_chain(tag, chain),
        None => return Ok(None),
    }
    Ok(Some(vault(c.bridge(), chain)))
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

/// SEND: locks a home token, or burns a wrapped one, out of the sender's
/// deposit, and sends the message. Answers the message's number.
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
    let (payload, locked) = match c.home(token) {
        // A WRAPPED TOKEN GOES ONLY HOME: burned here, released there.
        Some(wrapped) => {
            require(wrapped.home_chain == *to_chain, Error::WrappedGoesHome)?;
            c.transfer(token, &from, &Addr::own(bridge), amount, memo::BURNED, 0)?;
            c.burn(token, amount, memo::BURNED)?;
            let token = TokenRef { home: wrapped.home_chain, token: wrapped.home_token };
            (BridgePayload::Return(Return { token, amount, receiver }), false)
        }
        // A HOME TOKEN IS LOCKED in the vault for that chain.
        None => {
            let info = sendable_home_token(c, token)?;
            let vault = vault_of(c, to_chain, true)?.ok_or(Error::VaultTaken)?;
            c.transfer(token, &from, &vault, amount, memo::LOCKED, TERMS_VAULT)?;
            let lock = Lock { token: TokenRef { home: here, token }, precision: info.precision, maxIssued: info.max_issued, amount, receiver };
            (BridgePayload::Lock(lock), true)
        }
    };
    let bytes = payload::pack(&payload).ok_or(Error::PayloadTooLong)?;
    let seq = c.relay_send(to_chain, &bytes, days)?;
    c.emit(Event::Sent { seq, to_chain: *to_chain, token, amount, sender, receiver, locked });
    Ok(seq)
}

/// A PROVEN MESSAGE from the bridge of another chain: mints or releases
/// into the receiver's deposit. If it fails nothing is kept, the relay's
/// mark included, and the same proof can be delivered again.
pub fn on_message<C: Chain>(c: &mut C, sender: Account, channel: &ChannelId, from_chain: &ChainId, from_service: Account, payload: &[u8]) -> Result<()> {
    require(sender == c.relay(), Error::OnlyRelay)?;
    // ONLY ON THE ENDORSED CHANNEL of the chain it is from. A message
    // proven on any other channel of that chain (a false registration,
    // or a second true one) is not acted on: on two channels the bridge
    // would mint or release twice.
    let here = c.chain_id();
    require(*from_chain != here && c.endorsed(from_chain) == Some(*channel), Error::NotEndorsed)?;
    let bridge = c.bridge();
    require(from_service == bridge, Error::OnlyBridge)?;
    let message = payload::unpack(payload).ok_or(Error::BadPayload)?;
    let (receiver, amount) = match &message {
        BridgePayload::Lock(lock) => (lock.receiver, lock.amount),
        BridgePayload::Return(ret) => (ret.receiver, ret.amount),
    };
    require(amount > 0, Error::ZeroAmount)?;
    require(receiver != 0, Error::NoReceiver)?;
    let to = deposit(bridge, receiver);
    match message {
        BridgePayload::Lock(lock) => {
            // ONLY FROM THE TOKEN'S HOME CHAIN: one wrapped form per chain.
            require(lock.token.home == *from_chain, Error::LockNotFromHome)?;
            require(lock.precision <= tokens_core::MAX_PRECISION, Error::BadPayload)?;
            let local = match c.wrapped(from_chain, lock.token.token) {
                Some(local) => local,
                None => {
                    // The precision and the most that may be issued are
                    // the original's: a mint never fails for lack of room.
                    let local = c.create(lock.precision, lock.maxIssued, WRAPPED_FLAGS)?;
                    c.set_offer(local, KIND_DEPOSIT, TERMS_DEPOSIT)?;
                    let wrapped = Wrapped { home_chain: lock.token.home, home_token: lock.token.token, local };
                    c.put_wrapped(&wrapped);
                    c.emit(Event::WrappedCreated { wrapped });
                    local
                }
            };
            c.mint(local, amount, memo::MINTED)?;
            c.transfer(local, &Addr::own(bridge), &to, amount, memo::ARRIVED, 0)?;
            c.emit(Event::Arrived { from_chain: *from_chain, token: local, amount, receiver, minted: true });
        }
        BridgePayload::Return(ret) => {
            // ONLY ON THE TOKEN'S HOME CHAIN, and only for a token that
            // is this chain's own.
            require(ret.token.home == here, Error::ReturnNotHome)?;
            let token = ret.token.token;
            require(c.home(token).is_none(), Error::NotAHomeToken)?;
            // PAID FROM THE VAULT FOR THE CHAIN IT CAME FROM and from no
            // other: a faulty chain takes at most what was sent to it.
            let from = vault_of(c, from_chain, false)?.ok_or(Error::VaultShort)?;
            require(c.held(token, &from)? >= amount, Error::VaultShort)?;
            c.transfer(token, &from, &to, amount, memo::RELEASED, 0)?;
            c.emit(Event::Arrived { from_chain: *from_chain, token, amount, receiver, minted: false });
        }
    }
    Ok(())
}
