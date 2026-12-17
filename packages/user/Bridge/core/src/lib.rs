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
//! RECEIVING. `relay` calls nobody and never sees a message's body: it
//! is given the body's hash, and proves a fixed RECORD that names the
//! hash. Whoever carries a record's proof calls the bridge's own
//! [`receive`] with the record and the body; the bridge has `relay`
//! accept the record there (proven, not expired, not processed before),
//! checks ITSELF that the body hashes to what the record names, and acts
//! on the body and on nothing its caller says. A message the bridge will
//! not act on is REFUSED: the transaction fails, relay's mark with it,
//! and only that caller is affected. It can be tried again until it
//! expires.
//!
//! EXPIRY AND THE WAY BACK. A message not received by its expiry can be
//! VOIDED on the chain it was for, by anyone, for a while after; that
//! chain's relay then sends home a NOTICE naming the voided message's
//! number and body hash. Receiving the notice ([`receive`] again) RECORDS
//! the void; [`refund`], with the voided message's body, then gives its
//! SENDER the amount back: from the vault for a `Lock`, by giving the
//! wrapped token out again for a `Return`.
//!
//! THE BODY IS THE BRIDGE'S TO KEEP AVAILABLE: it is in the `sent` event,
//! on the sender's device and in the link the sender hands on, and it
//! can be rebuilt from what the sender knows. Without it a transfer can
//! be neither received nor refunded.
//!
//! THE INVARIANT, for a home token and one foreign chain B:
//!
//! > vault for B = wrapped supply on B + on its way to B + on its way from B
//!
//! where a message is on its way from when it is sent until it is
//! applied or refunded. `model` (tests) holds it after every step of long
//! random runs.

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
pub const TERMS_DEPOSIT: u8 =
    tokens_core::terms::TRUSTEE_WITHDRAWS | tokens_core::terms::BENEFICIARY_WITHDRAWS;
/// A vault's terms, stated by the transfer that opens it.
pub const TERMS_VAULT: u8 = tokens_core::terms::TRUSTEE_WITHDRAWS;
/// The pool's, likewise.
pub const TERMS_POOL: u8 = tokens_core::terms::TRUSTEE_WITHDRAWS;

/// What a home token must have given up to be sent: its issuer can then
/// neither take what is in a vault nor cancel the issuance, either of
/// which would leave the wrapped supply with nothing behind it.
pub const HOME_TOKEN_MUST: u8 =
    tokens_core::token_flag::UNRECALLABLE | tokens_core::token_flag::UNCANCELLABLE;
/// What a wrapped token is created with: the bridge, its issuer, can
/// never take, freeze or cancel.
pub const WRAPPED_FLAGS: u8 = tokens_core::token_flag::UNRECALLABLE
    | tokens_core::token_flag::UNFREEZABLE
    | tokens_core::token_flag::UNCANCELLABLE;

/// The memos of the bridge's own transfers, for people: the wallet shows
/// them as written. A NETWORK IS NAMED BY ITS CONFIRMED NAME, "another
/// network" where none is confirmed; never by an id.
pub mod memo {
    /// The most a memo may be, in bytes.
    pub const MOST: usize = 80;
    /// The bridge's own movements between its own holdings: what it
    /// issues to pay out goes into the pool first.
    pub const ISSUED: &str = "issued by the bridge to pay out";

    /// `before` + the network + `after`, within [`MOST`]: THE NAME IS CUT,
    /// never the words around it.
    fn worded(before: &str, network: &str, after: &str) -> String {
        let network = if network.is_empty() {
            "another network"
        } else {
            network
        };
        let mut room = MOST
            .saturating_sub(before.len() + after.len())
            .min(network.len());
        while !network.is_char_boundary(room) {
            room -= 1;
        }
        format!("{before}{}{after}", &network[..room])
    }

    /// What arrived from a network, into the receiver's holding.
    pub fn from(network: &str) -> String {
        worded("from ", network, "")
    }
    /// What was sent to a network, out of the sender's holding.
    pub fn to(network: &str) -> String {
        worded("to ", network, "")
    }
    /// What was not received there in time, back in the sender's holding.
    pub fn returned(network: &str) -> String {
        worded("returned: not received on ", network, " in time")
    }
}

pub fn deposit(bridge: Account, account: Account) -> Addr {
    Addr::escrow(bridge, account, KIND_DEPOSIT)
}

pub fn pool(bridge: Account) -> Addr {
    Addr::escrow(bridge, bridge, KIND_POOL)
}

/// The vault for one foreign chain: its tag is the first 8 bytes of the
/// chain's id.
pub fn vault(bridge: Account, chain: &ChainId) -> Addr {
    Addr::tagged(bridge, bridge, KIND_VAULT, vault_tag(chain))
}

/// A vault's tag: the first 8 bytes of the chain's id, as a number (a
/// tag is 64 bits, a chain id 256).
///
/// TWO CHAINS NEVER SHARE A VAULT, whatever their ids: the bridge keeps
/// the chain each tag was first used for (`Chain::vault_chain`) and
/// refuses a second chain under the same tag (`VaultTaken`). So what 64
/// bits decide is only whether a chain can be SERVED here: two honest
/// chains' ids share their first 8 bytes with odds of 1 in 2^64 for a
/// pair; and whoever makes a chain can grind its id (about 2^64 tries
/// for a chosen chain's tag) to have this bridge refuse one of the two,
/// the later one. Never funds.
pub fn vault_tag(chain: &ChainId) -> u64 {
    let mut first = [0u8; 8];
    first.copy_from_slice(&chain[..8]);
    u64::from_be_bytes(first)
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

/// What a wrapped token's home chain said of it, as the last `Lock` of
/// it carried: its name there and its issuer there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Heard {
    /// The number of its name there ([`payload::Lock::name`]); 0: none.
    pub name: u64,
    pub issuer: Account,
}

/// The most characters a token's name has (the token ledger's rule).
pub const NAME_MOST: usize = 18;

/// THE NETWORK PART of the names of a network's tokens here, from its
/// confirmed name: THE FIRST WORD of it, in lower case (from its first
/// letter, the run of `a`-`z` and `0`-`9`), at most what a name has room
/// for beside a hyphen and one character. A network that calls itself
/// `open-network` gives `open`. Empty: the name gives none.
pub fn network_part(network: &str) -> String {
    let name = network.to_lowercase();
    name.chars()
        .skip_while(|c| !c.is_ascii_lowercase())
        .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        .take(NAME_MOST - 2)
        .collect()
}

/// THE NAMES A WRAPPED TOKEN MAY BE GIVEN HERE, in the order they are
/// tried: ONE name of the token ledger each (at most [`NAME_MOST`]
/// characters, a 64-bit number), `<network part>-<home name>`.
///
/// - `network`: what the source network calls itself, as proven here
///   ([`network_part`] of it).
/// - `home`: the number of the token's name on its home chain, as its
///   `Lock` carried it. 0, or a number that is no name's code: no names.
///
/// THE HOME NAME IS KEPT WHOLE. Where the whole does not fit (or has no
/// 64-bit code), THE NETWORK PART IS CUT, from its end, down to one
/// character; if that is still too much, there is no such name.
///
/// The first is the plain one (`open-gold`). The others are for when the
/// bridge already has a token of that name: A DIGIT 2 TO 9 AFTER THE
/// NETWORK PART (`open2-gold` .. `open9-gold`), the part cut by one more
/// character where the digit needs the room.
///
/// THERE IS NO RECORD OF A NETWORK'S PART: two tokens of one network
/// have the same part only because this rule gives the same answer for
/// the same network name. Two networks whose names cut to the same
/// letters are NOT told apart as networks: their tokens are told apart
/// name by name, by the digit (`open-gold` and `open2-gold` may be the
/// same home name from two networks, while `open-silver` is the second
/// network's own), and equally a second token of ONE network with the
/// same home name gets a digit. Which network a token came from is the
/// bridge's own record of it (its home chain), never read from its name.
pub fn wrapped_names(network: &str, home: u64) -> Vec<u64> {
    let part = network_part(network);
    let Some(home) = payload::name_text(home) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for digit in ["", "2", "3", "4", "5", "6", "7", "8", "9"] {
        // The longest cut of the network part that gives a name.
        let name = (1..=part.len())
            .rev()
            .map(|kept| payload::name_number(&format!("{}{digit}-{home}", &part[..kept])))
            .find(|number| *number != payload::NO_NAME);
        // (A part that ends in a digit, cut, can give one text twice.)
        if let Some(name) = name.filter(|name| !names.contains(name)) {
            names.push(name);
        }
    }
    names
}

/// What the bridge reads of a token's record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenInfo {
    /// The token's issuer.
    pub issuer: Account,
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

/// A record relay accepted: who it is from, and the hash its body must have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Received {
    pub from_chain: ChainId,
    pub from_service: Account,
    pub body_hash: [u8; 32],
}

/// A message of this chain's bridge that the chain it was for VOIDED: it
/// was not received there by its expiry, and never will be. Keyed by the
/// CHANNEL the notice was accepted on and the message's number: a notice
/// forged on another channel of that chain is another row, and cannot
/// stand in the true one's place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoidedRow {
    /// The chain that voided: the one the message was for.
    pub chain: ChainId,
    /// The voided message's body hash.
    pub hash: [u8; 32],
    /// Its sender was given the amount back.
    pub paid: bool,
}

/// What became of a `receive` or a `refund`. Anything else is a refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing was done, and nothing was wrong: relay had processed the
    /// record already, the notice is of a void already recorded, or the
    /// refund was made before.
    Nothing = 0,
    /// A transfer: minted or released into the receiver's deposit.
    Applied = 1,
    /// A notice: the void is recorded, and its sender can be refunded.
    Voided = 2,
    /// The amount of a voided transfer went back into its sender's deposit.
    Refunded = 3,
}

/// Why the bridge refuses a message. One number each, for the pages.
pub mod reason {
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
    /// A chain whose id shares its vault's 8 bytes with another chain's.
    pub const VAULT_TAKEN: u8 = 11;
    /// An alternative this version of the bridge cannot read.
    pub const UNKNOWN_ALTERNATIVE: u8 = 12;
    /// A `Return` for more than the vault for that chain holds.
    pub const VAULT_SHORT: u8 = 13;
    /// The token's issuer has frozen the vault or the receiver's deposit.
    pub const FROZEN: u8 = 14;
    /// Its receiver is not an account here.
    pub const NO_ACCOUNT: u8 = 15;
    /// A notice, where taking a voided transfer back is switched off
    /// ([`super::REFUNDS_VOIDED`]), or one that is not a notice's bytes.
    pub const NO_REFUNDS: u8 = 16;
    /// `refund`: the voided transfer names nobody who sent it.
    pub const NO_SENDER: u8 = 17;
    /// `refund`: not a transfer this chain's bridge could have sent there.
    pub const NOT_OURS: u8 = 18;
    /// The body is not the one the proven record names.
    pub const NOT_THE_BODY: u8 = 19;
    /// `refund`: no notice says that transfer was voided on that channel.
    pub const NOT_VOIDED: u8 = 20;
    /// `refund`: the one who sent the voided transfer is not an account
    /// here now.
    pub const SENDER_GONE: u8 = 21;

    /// The reason in plain words.
    pub const fn words(reason: u8) -> &'static str {
        match reason {
            NOT_BRIDGE => "it was not sent by the bridge of the chain it came from",
            WRONG_CHANNEL => "this chain accepts transfers from that chain only on the channel its producers endorsed, and this came on another",
            MALFORMED => "this is not a transfer",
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
            FROZEN => "the token's issuer has frozen it",
            NO_ACCOUNT => "its receiver is not an account here",
            NO_REFUNDS => "this bridge does not take voided transfers back",
            NO_SENDER => "the voided transfer does not say who sent it",
            NOT_THE_BODY => "this is not the transfer that was sent",
            NOT_VOIDED => "that transfer cannot be given back yet: this chain has not been told that it was not received",
            NOT_OURS => "the voided transfer is not one this chain's bridge sent to that chain",
            SENDER_GONE => "the one who sent the voided transfer is not an account here",
            _ => "unknown",
        }
    }
}

/// WHETHER THE SENDER OF A VOIDED TRANSFER IS GIVEN IT BACK. The one
/// switch: `false`, and a notice is refused, so no void is recorded and
/// nothing can be refunded. See [`notice`], the one function that reads it.
pub const REFUNDS_VOIDED: bool = true;

/// The fewest days a transfer may be given to be received in.
pub const MIN_DAYS: u16 = 1;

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
    /// `name` of a token the bridge did not make.
    NotWrapped,
    VaultTaken,
    PayloadTooLong,
    TooFewDays,
    /// A message, or a refund, the bridge refuses: a [`reason`].
    Refused(u8),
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
            Error::NotWrapped => "that is not a token of another network".into(),
            Error::NoEndorsedChannel => {
                "this chain's producers have endorsed no channel to that chain, and bridge uses no other".into()
            }
            Error::VaultTaken => reason::words(reason::VAULT_TAKEN).into(),
            Error::PayloadTooLong => "the message is too long".into(),
            Error::TooFewDays => "a transfer is given at least a day to be received".into(),
            Error::Refused(reason) => reason::words(*reason).into(),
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
    /// `body`: the message's body, whose hash relay was given. Whoever
    /// carries the message needs it.
    Sent {
        seq: u64,
        to_chain: ChainId,
        token: Tid,
        amount: Amount,
        sender: Account,
        receiver: Account,
        locked: bool,
        body: Vec<u8>,
    },
    /// A message was applied: `minted` says whether a wrapped token was
    /// given out (a `Lock`) or a home token released (a `Return`).
    Arrived {
        from_chain: ChainId,
        token: Tid,
        amount: Amount,
        receiver: Account,
        minted: bool,
    },
    /// The first `Lock` of a home token made its wrapped token.
    WrappedCreated { wrapped: Wrapped },
    /// A notice was received on `channel`: this chain's message `seq` to
    /// `to_chain` was voided there. Its sender can be refunded.
    Voided {
        channel: ChannelId,
        seq: u64,
        to_chain: ChainId,
    },
    /// A voided transfer went back into its sender's deposit.
    Refunded {
        channel: ChannelId,
        seq: u64,
        to_chain: ChainId,
        token: Tid,
        amount: Amount,
        sender: Account,
    },
}

/// A CROSSING, as the totals count it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Crossing {
    /// A transfer left for that network.
    Sent,
    /// A transfer from that network was received here.
    Received,
    /// A transfer that had left was not received there in time and came
    /// back to its sender: it stays counted as sent, and is counted here.
    Returned,
}

/// How many transfers, and how much in the token's smallest unit. Exact:
/// the amount is 128 bits wide, so it cannot overflow by any number of
/// transfers of 64-bit amounts a chain could hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tally {
    pub transfers: u64,
    pub units: u128,
}
impl Tally {
    fn add(&mut self, amount: Amount) {
        self.transfers += 1;
        self.units += amount as u128;
    }
}

/// WHAT HAS CROSSED BETWEEN THIS CHAIN AND ONE OTHER, OF ONE TOKEN (the
/// token's number here): since the first transfer, and on the day of the
/// last one. ONE ROW for a (chain, token), written in place by every
/// crossing; nothing is kept for a transfer. For display: no rule reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Totals {
    pub sent: Tally,
    pub received: Tally,
    pub returned: Tally,
    /// The day (days since 1970, by this chain's block time) the two
    /// below are of: the day this row was last written (a transfer sent,
    /// received, or given back). Read on another day: they count for 0.
    pub day: u32,
    pub sent_that_day: Tally,
    pub received_that_day: Tally,
}
impl Totals {
    /// The totals after one more crossing, on `day`.
    pub fn with(mut self, what: Crossing, amount: Amount, day: u32) -> Totals {
        if day != self.day {
            self.day = day;
            self.sent_that_day = Tally::default();
            self.received_that_day = Tally::default();
        }
        match what {
            Crossing::Sent => {
                self.sent.add(amount);
                self.sent_that_day.add(amount);
            }
            Crossing::Received => {
                self.received.add(amount);
                self.received_that_day.add(amount);
            }
            Crossing::Returned => self.returned.add(amount),
        }
        self
    }
}

/// One more crossing in the totals of (chain, token).
fn count<C: Chain>(c: &mut C, chain: &ChainId, token: Tid, what: Crossing, amount: Amount) {
    let day = c.day();
    let totals = c.totals(chain, token).with(what, amount, day);
    c.put_totals(chain, token, &totals);
}

/// What the rules need: the bridge's own rows, relay, the accounts
/// service, and the token ledger as the bridge's own account sees it.
pub trait Chain {
    /// The bridge's own account, and relay's.
    fn bridge(&self) -> Account;
    fn relay(&self) -> Account;
    /// sha-256.
    fn hash(&self, bytes: &[u8]) -> [u8; 32];

    // The bridge's own tables.
    fn wrapped(&self, home_chain: &ChainId, home_token: Tid) -> Option<Tid>;
    fn home(&self, local: Tid) -> Option<Wrapped>;
    fn put_wrapped(&mut self, wrapped: &Wrapped);
    /// What a wrapped token's home chain last said of it; and keeping it.
    fn heard(&self, local: Tid) -> Option<Heard>;
    fn put_heard(&mut self, local: Tid, heard: &Heard);
    /// The chain a vault's tag was first used for.
    fn vault_chain(&self, tag: u64) -> Option<ChainId>;
    fn set_vault_chain(&mut self, tag: u64, chain: &ChainId);
    /// The void recorded from a notice accepted on `channel` for this
    /// chain's message `seq`. Kept for good: a notice can be sent again
    /// at any time.
    fn voided(&self, channel: &ChannelId, seq: u64) -> Option<VoidedRow>;
    fn put_voided(&mut self, channel: &ChannelId, seq: u64, row: &VoidedRow);
    /// The totals of what crossed between this chain and `chain` of the
    /// local token `token` (none yet: all zero), and keeping them.
    fn totals(&self, chain: &ChainId, token: Tid) -> Totals;
    fn put_totals(&mut self, chain: &ChainId, token: Tid, totals: &Totals);
    /// Today, in days since 1970 by this chain's block time.
    fn day(&mut self) -> u32;
    fn emit(&mut self, event: Event);

    // Relay.
    fn chain_id(&mut self) -> ChainId;
    /// The channel this chain's producers endorsed for a chain: none,
    /// or one, which never changes.
    fn endorsed(&mut self, chain: &ChainId) -> Option<ChannelId>;
    /// `relay.listen`: the bridge declares the one channel it accepts
    /// messages of a chain on. Again with the same channel: nothing.
    fn listen(&mut self, chain: &ChainId, channel: &ChannelId) -> Result<()>;
    /// `relay.accept` of the RECORD this action was called with, with its
    /// claims: proven on `channel`, not expired, for the bridge. `None`:
    /// processed already (accepted or voided). Anything else relay
    /// refuses itself, which fails the transaction.
    fn relay_accept(&mut self, channel: &ChannelId) -> Option<Received>;
    /// Has relay send a record naming `body_hash` to the bridge of
    /// `to_chain`, to be received within `days`; the message's number.
    fn relay_send(&mut self, to_chain: &ChainId, body_hash: &[u8; 32], days: u16) -> Result<u64>;
    /// What the chain of a channel calls itself, as proven on it; empty:
    /// nothing proven yet.
    fn network_name(&mut self, channel: &ChannelId) -> String;

    /// Whether an account exists: the test the token ledger applies
    /// before it holds anything for one.
    fn account_exists(&mut self, account: Account) -> bool;

    // The token ledger, as the bridge.
    fn token(&mut self, token: Tid) -> Option<TokenInfo>;
    fn accept(&mut self, token: Tid) -> Result<()>;
    fn set_offer(&mut self, token: Tid, kind: u8, terms: u8) -> Result<()>;
    fn create(&mut self, precision: u8, max_issued: Amount, flags: u8) -> Result<Tid>;
    fn mint(&mut self, token: Tid, amount: Amount, memo: &str) -> Result<()>;
    /// WHAT A TOKEN OF THIS CHAIN IS CALLED HERE, for a `Lock` of it: the
    /// number of its issuer's name for it; 0: it has none.
    fn home_name(&mut self, token: Tid) -> u64;
    /// The token ledger's issuer names: whether a token has one, whether
    /// the bridge has a token of that name (a name's number), and naming
    /// one (once, for good).
    fn is_named(&mut self, token: Tid) -> bool;
    fn name_taken(&mut self, name: u64) -> bool;
    fn set_name(&mut self, token: Tid, name: u64) -> Result<()>;
    /// What is at an address the bridge is a party of.
    fn look(&mut self, token: Tid, addr: &Addr) -> Result<Look>;
    /// `terms`: what the transfer expects of the destination, and what a
    /// row the bridge opens by it opens with; 0 states nothing.
    fn transfer(
        &mut self,
        token: Tid,
        from: &Addr,
        to: &Addr,
        amount: Amount,
        memo: &str,
        terms: u8,
    ) -> Result<()>;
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
    require(
        info.flags & tokens_core::token_flag::UNRECALLABLE != 0,
        Error::Recallable,
    )?;
    require(
        info.flags & tokens_core::token_flag::UNCANCELLABLE != 0,
        Error::Cancellable,
    )?;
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
pub fn send<C: Chain>(
    c: &mut C,
    sender: Account,
    token: Tid,
    amount: Amount,
    to_chain: &ChainId,
    receiver: Account,
    days: u16,
) -> Result<u64> {
    require(amount > 0, Error::ZeroAmount)?;
    require(receiver != 0, Error::NoReceiver)?;
    let here = c.chain_id();
    require(*to_chain != here, Error::ThisChain)?;
    // ONLY TO A CHAIN WITH AN ENDORSED CHANNEL: what comes back from it is
    // accepted on that channel and no other.
    let channel = c.endorsed(to_chain).ok_or(Error::NoEndorsedChannel)?;
    require(days >= MIN_DAYS, Error::TooFewDays)?;
    // The bridge must be listening to that chain to be told if this
    // transfer is voided there.
    c.listen(to_chain, &channel)?;
    let bridge = c.bridge();
    let from = deposit(bridge, sender);
    let to_there = memo::to(&c.network_name(&channel));
    // THE SENDER TRAVELS WITH THE MESSAGE: who is given the amount back
    // if it is not received in time and voided.
    let (payload, locked) = match c.home(token) {
        // A WRAPPED TOKEN GOES ONLY HOME: taken back here (into the pool,
        // not burned: `KIND_POOL`), released there.
        Some(wrapped) => {
            require(wrapped.home_chain == *to_chain, Error::WrappedGoesHome)?;
            c.transfer(token, &from, &pool(bridge), amount, &to_there, TERMS_POOL)?;
            let token = TokenRef {
                home: wrapped.home_chain,
                token: wrapped.home_token,
            };
            (
                BridgePayload::Return(Return {
                    token,
                    amount,
                    receiver,
                    sender: Some(sender),
                }),
                false,
            )
        }
        // A HOME TOKEN IS LOCKED in the vault for that chain.
        None => {
            let info = sendable_home_token(c, token)?;
            let tag = vault_tag(to_chain);
            match c.vault_chain(tag) {
                Some(used) => require(used == *to_chain, Error::VaultTaken)?,
                None => c.set_vault_chain(tag, to_chain),
            }
            c.transfer(
                token,
                &from,
                &vault(bridge, to_chain),
                amount,
                &to_there,
                TERMS_VAULT,
            )?;
            // ITS NAME AND ITS ISSUER HERE, read by the bridge itself: the
            // receiving chain names its wrapped form from them.
            // (A number that is no name's code is not sent as a name.)
            let name = Some(c.home_name(token))
                .filter(|number| payload::name_text(*number).is_some())
                .unwrap_or(payload::NO_NAME);
            let lock = Lock {
                token: TokenRef { home: here, token },
                precision: info.precision,
                maxIssued: info.max_issued,
                amount,
                receiver,
                name,
                issuer: info.issuer,
                sender: Some(sender),
            };
            (BridgePayload::Lock(lock), true)
        }
    };
    // Relay is given the body's hash and proves that; the body itself
    // goes out in the event, for whoever carries the message.
    let body = payload::pack(&payload).ok_or(Error::PayloadTooLong)?;
    let seq = c.relay_send(to_chain, &c.hash(&body), days)?;
    count(c, to_chain, token, Crossing::Sent, amount);
    c.emit(Event::Sent {
        seq,
        to_chain: *to_chain,
        token,
        amount,
        sender,
        receiver,
        locked,
        body,
    });
    Ok(seq)
}

/// What is to be done with a transfer: decided by reads alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// A `Lock`: into the receiver's deposit, `from_pool` out of the pool
    /// and `to_mint` minted; `local`: the wrapped token, if there is one yet.
    Mint {
        lock: Lock,
        local: Option<Tid>,
        from_pool: Amount,
        to_mint: Amount,
    },
    /// A `Return`: out of the vault for the chain it came from, into the
    /// receiver's deposit.
    Release {
        token: Tid,
        amount: Amount,
        receiver: Account,
    },
    /// Refused: a [`reason`].
    Refuse(u8),
}

/// JUDGES A TRANSFER from the bridge of `from_chain`, proven on that
/// chain's endorsed channel. READS ONLY: whatever it answers, nothing has
/// moved. What `receive` does, and what a page is told beforehand
/// (`judged` on the query service), are this one function.
pub fn judge<C: Chain>(c: &mut C, from_chain: &ChainId, payload: &[u8]) -> Result<Verdict> {
    let here = c.chain_id();
    let bridge = c.bridge();
    let message = match payload::unpack(payload) {
        Some(message) => message,
        // An alternative this version does not know is refused as such
        // (a later version may receive it, while it has not expired);
        // bytes that claim to be a `Lock` or a `Return` and are not can
        // never be one.
        None => {
            return Ok(match payload.first() {
                Some(alternative) if *alternative >= payload::ALTERNATIVES => {
                    Verdict::Refuse(reason::UNKNOWN_ALTERNATIVE)
                }
                _ => Verdict::Refuse(reason::MALFORMED),
            })
        }
    };
    let (amount, receiver) = match &message {
        BridgePayload::Lock(m) => (m.amount, m.receiver),
        BridgePayload::Return(m) => (m.amount, m.receiver),
    };
    if amount == 0 {
        return Ok(Verdict::Refuse(reason::ZERO_AMOUNT));
    }
    if receiver == 0 {
        return Ok(Verdict::Refuse(reason::NO_RECEIVER));
    }
    match message {
        BridgePayload::Lock(lock) => {
            // ONLY FROM THE TOKEN'S HOME CHAIN: one wrapped form per chain.
            if lock.token.home != *from_chain || *from_chain == here {
                return Ok(Verdict::Refuse(reason::LOCK_NOT_FROM_HOME));
            }
            if lock.precision > tokens_core::MAX_PRECISION {
                return Ok(Verdict::Refuse(reason::BAD_PRECISION));
            }
            // What the pool has is given out first; the rest is minted,
            // and must fit under the wrapped token's maximum.
            let local = c.wrapped(from_chain, lock.token.token);
            let (from_pool, room) = match local {
                Some(local) => {
                    let Some(info) = c.token(local) else {
                        return Ok(Verdict::Refuse(reason::PAST_MAXIMUM));
                    };
                    (
                        c.look(local, &pool(bridge))?.amount.min(amount),
                        info.max_issued.saturating_sub(info.issued),
                    )
                }
                None => (0, lock.maxIssued),
            };
            let to_mint = amount - from_pool;
            if to_mint > room {
                return Ok(Verdict::Refuse(reason::PAST_MAXIMUM));
            }
            if !c.account_exists(receiver) {
                return Ok(Verdict::Refuse(reason::NO_ACCOUNT));
            }
            // (A wrapped token cannot be frozen: `WRAPPED_FLAGS`.)
            Ok(Verdict::Mint {
                lock,
                local,
                from_pool,
                to_mint,
            })
        }
        BridgePayload::Return(ret) => {
            // ONLY ON THE TOKEN'S HOME CHAIN, and only for a token that
            // is this chain's own.
            if ret.token.home != here {
                return Ok(Verdict::Refuse(reason::RETURN_NOT_HOME));
            }
            let token = ret.token.token;
            if c.token(token).is_none() {
                return Ok(Verdict::Refuse(reason::NOT_A_HOME_TOKEN));
            }
            if c.home(token).is_some() {
                return Ok(Verdict::Refuse(reason::NOT_A_HOME_TOKEN));
            }
            // PAID FROM THE VAULT FOR THE CHAIN IT CAME FROM and from no
            // other: a faulty chain takes at most what was sent to it.
            match c.vault_chain(vault_tag(from_chain)) {
                Some(used) if used != *from_chain => {
                    return Ok(Verdict::Refuse(reason::VAULT_TAKEN))
                }
                // Nothing was ever locked for that chain.
                None => return Ok(Verdict::Refuse(reason::VAULT_SHORT)),
                Some(_) => {}
            }
            let locked = c.look(token, &vault(bridge, from_chain))?;
            if locked.amount < amount {
                return Ok(Verdict::Refuse(reason::VAULT_SHORT));
            }
            if !c.account_exists(receiver) {
                return Ok(Verdict::Refuse(reason::NO_ACCOUNT));
            }
            if locked.frozen || c.look(token, &deposit(bridge, receiver))?.frozen {
                return Ok(Verdict::Refuse(reason::FROZEN));
            }
            Ok(Verdict::Release {
                token,
                amount,
                receiver,
            })
        }
    }
}

/// Gives a wrapped token out into a deposit, AS ONE MOVEMENT of the whole
/// amount out of the pool: what the pool lacks is issued into the pool
/// first (the bridge's own movement between its own holdings), so the
/// person's history has one entry, of what they were sent.
fn give_out<C: Chain>(
    c: &mut C,
    local: Tid,
    to: &Addr,
    from_pool: Amount,
    to_mint: Amount,
    memo: &str,
) -> Result<()> {
    let bridge = c.bridge();
    if to_mint > 0 {
        c.mint(local, to_mint, memo::ISSUED)?;
        c.transfer(
            local,
            &Addr::own(bridge),
            &pool(bridge),
            to_mint,
            memo::ISSUED,
            TERMS_POOL,
        )?;
    }
    c.transfer(local, &pool(bridge), to, from_pool + to_mint, memo, 0)
}

/// A NOTICE from the relay of `from_chain`, accepted on `channel`: this
/// chain's message `seq` to that chain was not received there by its
/// expiry, was voided, and never will be received. RECORDED, under the
/// channel and the number; a second notice of the same void does nothing.
/// The one place that reads [`REFUNDS_VOIDED`].
fn notice<C: Chain>(
    c: &mut C,
    channel: &ChannelId,
    from_chain: &ChainId,
    body: &[u8],
) -> Result<Outcome> {
    require(REFUNDS_VOIDED, Error::Refused(reason::NO_REFUNDS))?;
    let voided = payload::unpack_voided(body).ok_or(Error::Refused(reason::MALFORMED))?;
    if c.voided(channel, voided.seq).is_some() {
        return Ok(Outcome::Nothing);
    }
    c.put_voided(
        channel,
        voided.seq,
        &VoidedRow {
            chain: *from_chain,
            hash: voided.bodyHash,
            paid: false,
        },
    );
    c.emit(Event::Voided {
        channel: *channel,
        seq: voided.seq,
        to_chain: *from_chain,
    });
    Ok(Outcome::Voided)
}

/// REFUND: gives the sender of a voided transfer its amount back, into
/// its deposit: what was locked for that chain comes out of its vault; a
/// wrapped token that was taken back is given out again, from the pool
/// and minted where the pool has since been given to others (the
/// original is still locked at home). ANYONE may call, with `body`: the
/// voided message's body. No proof is carried: the void was proven when
/// its notice was received, and the body must hash to what the notice
/// named.
///
/// `channel`: the one the notice was accepted on, which must be the
/// channel the bridge accepts for that chain; a row recorded under any
/// other pays nothing. Once: the row is marked paid, for good. Refused
/// while it cannot be paid (the issuer froze the vault); nothing is lost.
///
/// Relay voids a message only on its proof, and sends the notice to the
/// service that sent it: so the body is one this bridge sent to that
/// chain. What is checked here again costs nothing and bounds what a
/// faulty chain's forged notice can take: what is in ITS vault.
pub fn refund<C: Chain>(c: &mut C, channel: &ChannelId, seq: u64, body: &[u8]) -> Result<Outcome> {
    let row = c
        .voided(channel, seq)
        .ok_or(Error::Refused(reason::NOT_VOIDED))?;
    require(
        c.endorsed(&row.chain) == Some(*channel),
        Error::Refused(reason::WRONG_CHANNEL),
    )?;
    if row.paid {
        return Ok(Outcome::Nothing);
    }
    require(
        c.hash(body) == row.hash,
        Error::Refused(reason::NOT_THE_BODY),
    )?;
    let (here, bridge, to_chain) = (c.chain_id(), c.bridge(), row.chain);
    let message = payload::unpack(body).ok_or(Error::Refused(reason::MALFORMED))?;
    let (amount, sender) = match &message {
        BridgePayload::Lock(m) => (m.amount, m.sender),
        BridgePayload::Return(m) => (m.amount, m.sender),
    };
    require(amount > 0, Error::Refused(reason::ZERO_AMOUNT))?;
    let sender = sender
        .filter(|sender| *sender != 0)
        .ok_or(Error::Refused(reason::NO_SENDER))?;
    require(
        c.account_exists(sender),
        Error::Refused(reason::SENDER_GONE),
    )?;
    let to = deposit(bridge, sender);
    let returned = memo::returned(&c.network_name(channel));
    let token = match message {
        // LOCKED HERE and never given out there: a token of this chain,
        // out of the vault for that chain.
        BridgePayload::Lock(lock) => {
            let token = lock.token.token;
            require(
                lock.token.home == here && c.home(token).is_none() && c.token(token).is_some(),
                Error::Refused(reason::NOT_OURS),
            )?;
            require(
                c.vault_chain(vault_tag(&to_chain)) == Some(to_chain),
                Error::Refused(reason::VAULT_SHORT),
            )?;
            let from = vault(bridge, &to_chain);
            let locked = c.look(token, &from)?;
            require(locked.amount >= amount, Error::Refused(reason::VAULT_SHORT))?;
            require(
                !locked.frozen && !c.look(token, &to)?.frozen,
                Error::Refused(reason::FROZEN),
            )?;
            c.transfer(token, &from, &to, amount, &returned, 0)?;
            token
        }
        // TAKEN BACK HERE and never released there: a wrapped token whose
        // home is the chain that voided.
        BridgePayload::Return(ret) => {
            require(ret.token.home == to_chain, Error::Refused(reason::NOT_OURS))?;
            let local = c
                .wrapped(&to_chain, ret.token.token)
                .ok_or(Error::Refused(reason::NOT_OURS))?;
            let info = c.token(local).ok_or(Error::Refused(reason::NOT_OURS))?;
            let from_pool = c.look(local, &pool(bridge))?.amount.min(amount);
            let to_mint = amount - from_pool;
            require(
                to_mint <= info.max_issued.saturating_sub(info.issued),
                Error::Refused(reason::PAST_MAXIMUM),
            )?;
            give_out(c, local, &to, from_pool, to_mint, &returned)?;
            local
        }
    };
    c.put_voided(channel, seq, &VoidedRow { paid: true, ..row });
    count(c, &to_chain, token, Crossing::Returned, amount);
    c.emit(Event::Refunded {
        channel: *channel,
        seq,
        to_chain,
        token,
        amount,
        sender,
    });
    Ok(Outcome::Refunded)
}

/// NAMES A WRAPPED TOKEN in the token ledger, once: the first of
/// [`wrapped_names`] (the source network's confirmed name, what its home
/// chain calls it) that the bridge has no token of yet. Nothing is done,
/// and nothing fails, where it cannot be named YET (the network's name
/// is not proven) or AT ALL (the home chain gave no name, the home name
/// leaves no room for a network part, or the plain name and each of its
/// digits 2 to 9 are taken). True: it has a name after this.
fn name_wrapped<C: Chain>(c: &mut C, channel: &ChannelId, local: Tid) -> Result<bool> {
    if c.is_named(local) {
        return Ok(true);
    }
    let Some(heard) = c.heard(local) else {
        return Ok(false);
    };
    let network = c.network_name(channel);
    for name in wrapped_names(&network, heard.name) {
        if !c.name_taken(name) {
            c.set_name(local, name)?;
            return Ok(true);
        }
    }
    Ok(false)
}

/// NAMES A WRAPPED TOKEN that could not be named when it arrived (the
/// source network's name was not proven yet). ANYONE may call: it only
/// copies what is proven and what the home chain said. False: it still
/// has no name.
pub fn name<C: Chain>(c: &mut C, local: Tid) -> Result<bool> {
    let wrapped = c.home(local).ok_or(Error::NotWrapped)?;
    let channel = c
        .endorsed(&wrapped.home_chain)
        .ok_or(Error::NoEndorsedChannel)?;
    name_wrapped(c, &channel, local)
}

/// DECLARES TO RELAY THE CHANNEL THE BRIDGE ACCEPTS a chain's messages
/// on: the one this chain's producers endorsed. Anyone may call; `send`
/// and `receive` do it themselves.
pub fn listen<C: Chain>(c: &mut C, chain: &ChainId) -> Result<ChannelId> {
    let channel = c.endorsed(chain).ok_or(Error::NoEndorsedChannel)?;
    c.listen(chain, &channel)?;
    Ok(channel)
}

/// RECEIVE: has relay accept the record this action was called with, on
/// `channel`, checks `body` against it, and acts on the body. ANYONE may
/// call. `from_chain`: the chain the record says it is from (relay
/// proves it, or refuses).
///
/// `Nothing`: relay had processed it already; nothing is done and nothing
/// fails, so that whoever comes second loses nothing else of their
/// transaction. A message the bridge will not act on is refused.
pub fn receive<C: Chain>(
    c: &mut C,
    channel: &ChannelId,
    from_chain: &ChainId,
    body: &[u8],
) -> Result<Outcome> {
    let here = c.chain_id();
    require(*from_chain != here, Error::Refused(reason::WRONG_CHANNEL))?;
    // ONLY ON THE ENDORSED CHANNEL of the chain it is from. On two
    // channels the bridge would mint or release twice; over a false one a
    // wrapped token could be made and sent home for a true `Return`.
    let accepted = listen(c, from_chain)?;
    require(accepted == *channel, Error::Refused(reason::WRONG_CHANNEL))?;
    // NOTHING IS WRITTEN BEFORE THIS POINT for a message on any other
    // channel: a notice forged on a false channel records nothing.
    let Some(message) = c.relay_accept(channel) else {
        return Ok(Outcome::Nothing);
    };
    require(
        message.from_chain == *from_chain,
        Error::Refused(reason::WRONG_CHANNEL),
    )?;
    // RELAY PROVED A HASH. That these bytes are the body it names is the
    // bridge's own check: without it anybody could bring a body of their
    // choosing beside a true record.
    require(
        c.hash(body) == message.body_hash,
        Error::Refused(reason::NOT_THE_BODY),
    )?;
    let bridge = c.bridge();
    let from_there = memo::from(&c.network_name(channel));
    // Only the sending chain's relay can send as `relay`: a notice.
    if message.from_service == c.relay() {
        return notice(c, channel, from_chain, body);
    }
    // Any other service of the sending chain could otherwise mint.
    require(
        message.from_service == bridge,
        Error::Refused(reason::NOT_BRIDGE),
    )?;
    match judge(c, from_chain, body)? {
        Verdict::Refuse(reason) => Err(Error::Refused(reason)),
        Verdict::Mint {
            lock,
            local,
            from_pool,
            to_mint,
        } => {
            let local = match local {
                Some(local) => local,
                None => {
                    // The precision and the most that may be issued are
                    // the original's.
                    let local = c.create(lock.precision, lock.maxIssued, WRAPPED_FLAGS)?;
                    c.set_offer(local, KIND_DEPOSIT, TERMS_DEPOSIT)?;
                    let wrapped = Wrapped {
                        home_chain: lock.token.home,
                        home_token: lock.token.token,
                        local,
                    };
                    c.put_wrapped(&wrapped);
                    c.emit(Event::WrappedCreated { wrapped });
                    local
                }
            };
            // WHAT ITS HOME CHAIN SAYS OF IT, kept as last heard; and its
            // name here, given once, as soon as it can be.
            let heard = Heard {
                name: lock.name,
                issuer: lock.issuer,
            };
            if c.heard(local) != Some(heard) {
                c.put_heard(local, &heard);
            }
            name_wrapped(c, channel, local)?;
            give_out(
                c,
                local,
                &deposit(bridge, lock.receiver),
                from_pool,
                to_mint,
                &from_there,
            )?;
            count(c, from_chain, local, Crossing::Received, lock.amount);
            c.emit(Event::Arrived {
                from_chain: *from_chain,
                token: local,
                amount: lock.amount,
                receiver: lock.receiver,
                minted: true,
            });
            Ok(Outcome::Applied)
        }
        Verdict::Release {
            token,
            amount,
            receiver,
        } => {
            c.transfer(
                token,
                &vault(bridge, from_chain),
                &deposit(bridge, receiver),
                amount,
                &from_there,
                0,
            )?;
            count(c, from_chain, token, Crossing::Received, amount);
            c.emit(Event::Arrived {
                from_chain: *from_chain,
                token,
                amount,
                receiver,
                minted: false,
            });
            Ok(Outcome::Applied)
        }
    }
}
