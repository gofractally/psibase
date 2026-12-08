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
//! totals. Its tables say which local token stands for which home token,
//! which lane an account chose for a chain, and which endorsed channel
//! it first used for a chain.
//!
//! LANES. A relay channel is one chain's registration of another, and two
//! chains hold one each for the other. A transfer names both: its
//! [`Lane`]. Vaults and wrapped tokens are per lane, and a message is
//! accepted only when it was proven on its lane's channel, so each
//! message can be delivered on one channel only, hence once.
//!
//! THE INVARIANT, for a home token, one foreign chain B and one lane:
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
/// A relay channel: one chain's registration of another chain, named by
/// that chain's id and the producers the registration started from.
pub type ChannelId = [u8; 32];

/// DEPOSIT `{bridge, account, 16}`: tokens an account has put in before
/// it sends them, and tokens that have arrived for it before it takes
/// them. The account moves them in and out; so does the bridge, which
/// takes from it only in that account's own `send`.
pub const KIND_DEPOSIT: u8 = tokens_core::kind::FIRST_FREE;
/// VAULT `{bridge, bridge, 17, lane}`: on a token's home chain, what is
/// locked for one foreign chain on one lane. Only the bridge moves it,
/// and only on a `Return` proven on that lane.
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

/// THE LANE of a transfer between a token's home chain and a foreign
/// chain: on each of the two chains, the channel its messages from the
/// other must be proven on. `None`: the channel that chain's producers
/// endorsed (the first one this bridge used for the other chain, for
/// good: [`default_channel`]). Both `None` is the default lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Lane {
    /// On the token's home chain: what a `Return` must be proven on.
    pub home: Option<ChannelId>,
    /// On the foreign chain: what a `Lock` must be proven on.
    pub foreign: Option<ChannelId>,
}

impl Lane {
    pub const DEFAULT: Lane = Lane { home: None, foreign: None };
    pub fn is_default(&self) -> bool {
        *self == Lane::DEFAULT
    }
    /// The bytes a lane other than the default is named by, with the
    /// other chain: what [`Chain::hash`] is given for its id.
    pub fn bytes(&self, other_chain: &ChainId) -> Vec<u8> {
        let mut out = Vec::with_capacity(98);
        out.extend_from_slice(other_chain);
        for side in [&self.home, &self.foreign] {
            out.push(side.is_some() as u8);
            out.extend_from_slice(&side.unwrap_or([0; 32]));
        }
        out
    }
}

/// AN ACCOUNT'S EXPLICIT CHOICE for a chain, in its own terms: the
/// channel of this chain (`mine`) and of the other (`theirs`) its
/// transfers use; `None` for the endorsed one. Never both `None`: that
/// is no choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub mine: Option<ChannelId>,
    pub theirs: Option<ChannelId>,
}

/// What names a lane to a foreign chain in the bridge's keys: the other
/// chain's id for the default lane, a hash of the chain and the lane's
/// two channels for any other.
pub fn lane_id<C: Chain>(c: &C, other_chain: &ChainId, lane: &Lane) -> [u8; 32] {
    if lane.is_default() {
        *other_chain
    } else {
        c.hash(&lane.bytes(other_chain))
    }
}

pub fn deposit(bridge: Account, account: Account) -> Addr {
    Addr::escrow(bridge, account, KIND_DEPOSIT)
}

/// The vault of a lane: its tag is the first 16 bytes of the lane's id.
/// For the default lane that is the foreign chain's id: one vault per
/// foreign chain.
pub fn vault(bridge: Account, lane_id: &[u8; 32]) -> Addr {
    let mut first = [0u8; 16];
    first.copy_from_slice(&lane_id[..16]);
    Addr::tagged(bridge, bridge, KIND_VAULT, u128::from_be_bytes(first))
}

/// A wrapped token: the local token that stands for a home token that
/// arrives on one lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wrapped {
    pub home_chain: ChainId,
    pub lane: Lane,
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

/// What the relay says of a channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelInfo {
    /// The chain the channel is a registration of.
    pub chain: ChainId,
    /// Whether this chain's producers endorse it now.
    pub endorsed: bool,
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
    EndorsementMoved,
    NoSuchChannel,
    OnlyRelay,
    OnlyBridge,
    BadPayload,
    WrongChannel,
    /// The receiver named: the transfer is on a lane other than the
    /// default, and the receiver has not chosen that lane.
    NotChosen(Account),
    LockNotFromHome,
    ReturnNotHome,
    NotAHomeToken,
    VaultShort,
    PayloadTooLong,
}

impl Error {
    /// The refusal in plain words. `name`: an account's name.
    pub fn message(&self, name: impl Fn(Account) -> String) -> String {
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
                "no channel to that chain is endorsed by this chain's producers; choose a channel explicitly to use one that is not".into()
            }
            Error::EndorsementMoved => {
                "this chain's producers now endorse another channel to that chain than the one bridge first used; transfers on the endorsed channel are stopped".into()
            }
            Error::NoSuchChannel => "no such channel to that chain".into(),
            Error::OnlyRelay => "only relay delivers a message to bridge".into(),
            Error::OnlyBridge => "a message is accepted only from the bridge of the sending chain".into(),
            Error::BadPayload => "this is not a bridge message".into(),
            Error::WrongChannel => "this transfer must be proven on another channel than the one it was delivered on".into(),
            Error::NotChosen(receiver) => {
                format!("{} has not chosen to accept transfers over this channel", name(*receiver))
            }
            Error::LockNotFromHome => "a token arrives only from its home chain".into(),
            Error::ReturnNotHome => "a wrapped token returns only to its home chain, and this is not it".into(),
            Error::NotAHomeToken => "this chain is not the home of that token".into(),
            Error::VaultShort => "the vault for that chain holds too little".into(),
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
    Sent { seq: u64, to_chain: ChainId, lane: Lane, token: Tid, amount: Amount, sender: Account, receiver: Account, locked: bool },
    /// A message arrived: `minted` says whether a wrapped token was
    /// minted (a `Lock`) or a home token released (a `Return`).
    Arrived { from_chain: ChainId, lane: Lane, token: Tid, amount: Amount, receiver: Account, minted: bool },
    /// The first `Lock` of a home token on a lane made its wrapped token.
    WrappedCreated { wrapped: Wrapped },
}

/// What the rules need: the bridge's own rows, the relay, and the token
/// ledger as the bridge's own account sees it.
pub trait Chain {
    /// The bridge's own account, and the relay's.
    fn bridge(&self) -> Account;
    fn relay(&self) -> Account;
    /// sha-256.
    fn hash(&self, bytes: &[u8]) -> [u8; 32];

    // The bridge's own tables.
    /// The wrapped token of a home token on a lane, by the lane's id.
    fn wrapped(&self, lane_id: &[u8; 32], home_token: Tid) -> Option<Tid>;
    fn home(&self, local: Tid) -> Option<Wrapped>;
    fn put_wrapped(&mut self, lane_id: &[u8; 32], wrapped: &Wrapped);
    /// The lane an account chose for a chain, if it did.
    fn choice(&self, account: Account, chain: &ChainId) -> Option<Choice>;
    fn set_choice(&mut self, account: Account, chain: &ChainId, choice: Option<&Choice>);
    /// The endorsed channel the bridge first used for a chain.
    fn pinned(&self, chain: &ChainId) -> Option<ChannelId>;
    fn pin(&mut self, chain: &ChainId, channel: &ChannelId);
    fn emit(&mut self, event: Event);

    // The relay.
    fn chain_id(&mut self) -> ChainId;
    /// The channel this chain's producers endorse for a chain now.
    fn endorsed(&mut self, chain: &ChainId) -> Option<ChannelId>;
    fn channel(&mut self, channel: &ChannelId) -> Option<ChannelInfo>;
    /// The channel the message now being delivered was proven on.
    fn delivering(&mut self) -> ChannelId;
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

/// A channel of this chain an account or a message names for `chain`.
fn named_channel<C: Chain>(c: &mut C, channel: &ChannelId, chain: &ChainId, error: Error) -> Result<()> {
    let info = c.channel(channel).ok_or(error)?;
    require(info.chain == *chain, error)
}

/// THE DEFAULT CHANNEL for a chain: the one this chain's producers
/// endorse, which must be the one the bridge first used for that chain.
///
/// PINNED, because the relay records a delivery per channel: were the
/// default to follow a moved endorsement, a message delivered on the
/// first channel could be delivered again on the second, and mint or
/// release twice. With no channel endorsed there is no default.
pub fn default_channel<C: Chain>(c: &mut C, chain: &ChainId) -> Result<ChannelId> {
    let endorsed = c.endorsed(chain).ok_or(Error::NoEndorsedChannel)?;
    match c.pinned(chain) {
        Some(pinned) => require(pinned == endorsed, Error::EndorsementMoved)?,
        None => c.pin(chain, &endorsed),
    }
    Ok(endorsed)
}

/// AN ACCOUNT NAMES THE LANE IT USES FOR A CHAIN: the channel of this
/// chain (`mine`) and of the other (`theirs`), either `None` for the
/// endorsed one; both `None` goes back to the default lane. Its own
/// `send` of a token of this chain to that chain then travels on that
/// lane, and what arrives for it on that lane is accepted.
pub fn use_channel<C: Chain>(c: &mut C, sender: Account, chain: &ChainId, mine: Option<&ChannelId>, theirs: Option<&ChannelId>) -> Result<()> {
    let here = c.chain_id();
    require(*chain != here, Error::ThisChain)?;
    if let Some(mine) = mine {
        named_channel(c, mine, chain, Error::NoSuchChannel)?;
    }
    let choice = Choice { mine: mine.copied(), theirs: theirs.copied() };
    c.set_choice(sender, chain, if mine.is_none() && theirs.is_none() { None } else { Some(&choice) });
    Ok(())
}

/// SEND: locks a home token, or burns a wrapped one, out of the sender's
/// deposit, and sends the message. Answers the message's number.
pub fn send<C: Chain>(c: &mut C, sender: Account, token: Tid, amount: Amount, to_chain: &ChainId, receiver: Account, days: u16) -> Result<u64> {
    require(amount > 0, Error::ZeroAmount)?;
    require(receiver != 0, Error::NoReceiver)?;
    let here = c.chain_id();
    require(*to_chain != here, Error::ThisChain)?;
    let bridge = c.bridge();
    let from = deposit(bridge, sender);
    let (payload, lane, locked) = match c.home(token) {
        // A WRAPPED TOKEN GOES ONLY HOME, on the lane it came on: burned
        // here, released there.
        Some(wrapped) => {
            require(wrapped.home_chain == *to_chain, Error::WrappedGoesHome)?;
            c.transfer(token, &from, &Addr::own(bridge), amount, memo::BURNED, 0)?;
            c.burn(token, amount, memo::BURNED)?;
            let lane = wrapped.lane;
            let token = TokenRef { home: wrapped.home_chain, token: wrapped.home_token };
            let ret = Return { token, amount, receiver, homeChannel: lane.home, foreignChannel: lane.foreign };
            (BridgePayload::Return(ret), lane, false)
        }
        // A HOME TOKEN IS LOCKED in the vault of the lane the sender
        // uses for that chain: the one it chose, or the default. Never a
        // channel the producers have not endorsed that the sender did
        // not name.
        None => {
            let info = sendable_home_token(c, token)?;
            let lane = match c.choice(sender, to_chain) {
                Some(choice) => Lane { home: choice.mine, foreign: choice.theirs },
                None => Lane::DEFAULT,
            };
            match &lane.home {
                Some(mine) => named_channel(c, mine, to_chain, Error::NoSuchChannel)?,
                None => drop(default_channel(c, to_chain)?),
            }
            let id = lane_id(c, to_chain, &lane);
            c.transfer(token, &from, &vault(bridge, &id), amount, memo::LOCKED, TERMS_VAULT)?;
            let lock = Lock {
                token: TokenRef { home: here, token },
                precision: info.precision,
                maxIssued: info.max_issued,
                amount,
                receiver,
                homeChannel: lane.home,
                foreignChannel: lane.foreign,
            };
            (BridgePayload::Lock(lock), lane, true)
        }
    };
    let bytes = payload::pack(&payload).ok_or(Error::PayloadTooLong)?;
    let seq = c.relay_send(to_chain, &bytes, days)?;
    c.emit(Event::Sent { seq, to_chain: *to_chain, lane, token, amount, sender, receiver, locked });
    Ok(seq)
}

/// A PROVEN MESSAGE from the bridge of another chain: mints or releases
/// into the receiver's deposit. If it fails nothing is kept, the relay's
/// mark included, and the same proof can be delivered again.
pub fn on_message<C: Chain>(c: &mut C, sender: Account, from_chain: &ChainId, from_service: Account, payload: &[u8]) -> Result<()> {
    require(sender == c.relay(), Error::OnlyRelay)?;
    let bridge = c.bridge();
    require(from_service == bridge, Error::OnlyBridge)?;
    let message = payload::unpack(payload).ok_or(Error::BadPayload)?;
    let here = c.chain_id();
    require(*from_chain != here, Error::WrongChannel)?;
    // The lane, in this chain's terms: its own channel and the other's.
    let (lane, mine, theirs, receiver, amount) = match &message {
        BridgePayload::Lock(m) => (Lane { home: m.homeChannel, foreign: m.foreignChannel }, m.foreignChannel, m.homeChannel, m.receiver, m.amount),
        BridgePayload::Return(m) => (Lane { home: m.homeChannel, foreign: m.foreignChannel }, m.homeChannel, m.foreignChannel, m.receiver, m.amount),
    };
    require(amount > 0, Error::ZeroAmount)?;
    require(receiver != 0, Error::NoReceiver)?;
    // PROVEN ON ITS LANE'S CHANNEL AND NO OTHER. The relay delivers a
    // message once on a channel; this makes it once.
    let expected = match mine {
        Some(named) => {
            named_channel(c, &named, from_chain, Error::WrongChannel)?;
            named
        }
        None => default_channel(c, from_chain)?,
    };
    require(c.delivering() == expected, Error::WrongChannel)?;
    // A LANE OTHER THAN THE DEFAULT reaches only an account that chose it.
    if !lane.is_default() {
        require(c.choice(receiver, from_chain) == Some(Choice { mine, theirs }), Error::NotChosen(receiver))?;
    }
    let id = lane_id(c, from_chain, &lane);
    let to = deposit(bridge, receiver);
    match message {
        BridgePayload::Lock(lock) => {
            // ONLY FROM THE TOKEN'S HOME CHAIN: one wrapped form per chain and lane.
            require(lock.token.home == *from_chain, Error::LockNotFromHome)?;
            let local = match c.wrapped(&id, lock.token.token) {
                Some(local) => local,
                None => {
                    // The precision and the most that may be issued are
                    // the original's: a mint never fails for lack of room.
                    let local = c.create(lock.precision, lock.maxIssued, WRAPPED_FLAGS)?;
                    c.set_offer(local, KIND_DEPOSIT, TERMS_DEPOSIT)?;
                    let wrapped = Wrapped { home_chain: lock.token.home, lane, home_token: lock.token.token, local };
                    c.put_wrapped(&id, &wrapped);
                    c.emit(Event::WrappedCreated { wrapped });
                    local
                }
            };
            c.mint(local, amount, memo::MINTED)?;
            c.transfer(local, &Addr::own(bridge), &to, amount, memo::ARRIVED, 0)?;
            c.emit(Event::Arrived { from_chain: *from_chain, lane, token: local, amount, receiver, minted: true });
        }
        BridgePayload::Return(ret) => {
            // ONLY ON THE TOKEN'S HOME CHAIN, and only for a token that
            // is this chain's own.
            require(ret.token.home == here, Error::ReturnNotHome)?;
            let token = ret.token.token;
            require(c.home(token).is_none(), Error::NotAHomeToken)?;
            // PAID FROM THE VAULT OF ITS LANE and from no other: a
            // faulty chain takes at most what was sent to it.
            let from = vault(bridge, &id);
            require(c.held(token, &from)? >= amount, Error::VaultShort)?;
            c.transfer(token, &from, &to, amount, memo::RELEASED, 0)?;
            c.emit(Event::Arrived { from_chain: *from_chain, lane, token, amount, receiver, minted: false });
        }
    }
    Ok(())
}
