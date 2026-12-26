//! Backed tokens for ETH and for any ERC20 coin the vault registered,
//! deterministic 2-of-3 vault batches and proof-only settlement.
//!
//! A COIN is one row ([`Coin`]): ETH (the contract address of all zeros,
//! made by `init`, with the token named `eth`) or an ERC20 contract whose
//! registration by the vault was proven (`register`). Each coin has a
//! `tokens` token of its own that the bridge controls, with the coin's
//! places as its precision, and its own counts: nothing of one coin is
//! ever counted with another. Where a coin's token is:
//!
//! - `<token>.<account>.16`: what the bridge HOLDS FOR an account. The
//!   bridge offers this escrow (deposits land, it moves in part, and its
//!   beneficiary may withdraw from it), so a user puts a withdrawal's
//!   allowance into it with one `tokens.transfer`, and everything the
//!   bridge pays anybody (a deposit's credit, the treasury's fee, the
//!   publisher's bounty, a cancelled allowance) is paid INTO it: a
//!   trustee's deposit into its own escrow lands whatever the account has
//!   said about the token, so no payment waits to be accepted and none can
//!   make a proof fail.
//! - the bridge's own balance of the token: exactly the allowances LOCKED
//!   for withdrawals that were asked for (`Coin::locked`). The bridge
//!   rejects the token for its own balance, so nobody else can put
//!   anything there; what it mints leaves in the same action.
//!
//! A coin's token has no name until the `eth` account gives it one, once,
//! with the token service's own `setName` (it is then `eth.<name>`; until
//! then `eth.#<number>`). The bridge has no action that names a token and
//! never reads a name, or anything else, from a coin's contract: all it
//! knows of a coin is what the vault's `Registered` event said.
//!
//! WHAT A WALLET SHOWS OF A TOKEN is registered with the token service
//! where the token is made (`tokens.describe`), and no wallet asks the
//! bridge's own code for it: ETH's is [`DESCRIPTION`]; a coin's is its
//! contract's address, whole and in the checksum form
//! ([`coin_description`]), which is all the bridge can say of it for
//! certain. The `eth` account may put other words there when it names the
//! coin. What the bridge holds for an account is named [`HELD_NAME`]
//! (`tokens.nameKind`).
//!
//! WHAT IS KEPT, AND FOR HOW LONG. A credited deposit, a finished request
//! (paid or cancelled) and a settled batch are history: each is kept
//! [`RETENTION_SECONDS`] (548 days) from when it was credited, finished or
//! settled, as the token service keeps its transfer history. Each new
//! record of a kind removes up to [`PRUNE_PER_RECORD`] expired ones of
//! that kind, oldest first, and `clean` removes up to [`MAX_CLEAN`] more.
//! An open request and an outstanding batch never expire. That a deposit
//! was credited is NOT history: it is a bit of [`Credited`], which is
//! never removed, so a deposit is credited once however old it is.
use ethbridge_core as bridge;
use ethrelay_core as eth;
use psibase::services::tokens::{self, Address, Wrapper as Tokens};
use psibase::*;

pub use bridge::ETH;
/// An Ethereum address, as bytes: an account, or a coin's contract.
pub type EthAddress = [u8; 20];
/// A hash of 32 bytes: an Ethereum block's, a batch's digest.
pub type Hash = [u8; 32];

/// The type of the escrow the bridge holds for an account
/// (`<token>.<account>.16`): the first a trustee may give a meaning.
pub const HELD: tokens::Kind = tokens::Kind::FIRST_FREE;
/// The terms of the bridge's offer for it: the account (its beneficiary)
/// may withdraw what is not locked, the bridge (its trustee) takes a
/// withdrawal's allowance out of it, and any part may leave. Its trustee
/// and its beneficiary deposit into it; nobody else does.
pub const HELD_SETTINGS: tokens::Terms =
    tokens::Terms::TRUSTEE_WITHDRAWS.with(tokens::Terms::BENEFICIARY_WITHDRAWS);
/// The name of ETH's token: with the bridge's account `eth` as its issuer
/// the token is called `eth` (a name that is its issuer's account name is
/// shown alone).
pub const TOKEN_NAME: &str = "eth";
/// The bridge's fee on a deposit from the first day, in hundredths of a
/// percent: 1%, as the Bitcoin bridge's. For what the deposits do not pay
/// for themselves: the signers, and moving the vault to new keys.
/// `setDepFees` announces another, never above this (`bridge::split`
/// refuses a larger one).
pub const DEPOSIT_FEE_BPS: u16 = 100;
/// The share of that fee that goes to whoever proved the deposit, from the
/// first day, in hundredths of a percent: half. The rest is the treasury's.
pub const PROVER_SHARE_BPS: u16 = 5000;
/// How far ahead a change of the fee is announced: a day, so that a deposit
/// already on its way on Ethereum is credited on the terms its sender read.
pub const FEE_NOTICE_SECONDS: u64 = 86_400;
/// What the bridge gives up for every token it creates: all three of an
/// issuer's rights over what others hold. It can neither take a token
/// back, freeze it nor cancel it, as psi's issuer cannot; an exchange lists
/// only such a token. It still mints and burns, which is the bridge's work.
pub const GIVEN_UP: tokens::TokenSettings = tokens::TokenSettings::UNRECALLABLE
    .with(tokens::TokenSettings::UNFREEZABLE)
    .with(tokens::TokenSettings::UNCANCELLABLE);
/// What ETH's token is, in the bridge's words: a wallet shows it beside
/// the token's unique name (`tokens.describe`: at most 60 characters). No
/// token of the bridge has a display name or words for a coin's rim: each
/// is shown by its unique name.
pub const DESCRIPTION: &str = "Ether, kept 1 for 1 by the bridge";
/// The bridge's name for what it holds for an account ([`HELD`]): a wallet
/// shows it under the bridge's account name where it would otherwise say
/// the kind's number (`tokens.nameKind`: at most 24 bytes). They are the
/// words of the app's own Bridge screen, and the Bitcoin bridge's.
pub const HELD_NAME: &str = "Held for you";
/// What a coin's token is, in the bridge's words: the contract it stands
/// for, whole, as an Ethereum wallet writes it (56 characters of the 60 a
/// description may have). A contract's own name and symbol are a
/// stranger's words, and an address cut short can be imitated: this is
/// what a person compares before they trust a coin's name.
pub fn coin_description(contract: &EthAddress) -> String {
    format!("Ethereum coin {}", bridge::address_text(contract))
}
/// The decimals of ETH, and the places its units have here (one is 10 gwei).
pub const ETH_DECIMALS: u8 = 18;
pub const ETH_PLACES: u8 = 8;

/// How long a credited deposit, a finished request and a settled batch are
/// kept: 548 days, the token service's own figure for its history.
pub const RETENTION_SECONDS: u64 = 548 * 86_400;
/// How many expired records of its kind each new record removes.
pub const PRUNE_PER_RECORD: u32 = 2;
/// The most records one call of `clean` removes.
pub const MAX_CLEAN: u32 = 64;
/// How many deposit numbers one row of [`Credited`] covers.
pub const CREDITED_PER_ROW: u64 = 256;

/// What the bridge holds for `account`.
pub fn held_for(account: AccountNumber) -> Address {
    Address::held(SERVICE, account, HELD)
}

/// WHAT THE BRIDGE SAYS, as it happens, to the accounts it concerns: its
/// UI events. A client that shows the bridge reads its query service once
/// (`eth+1`) and from then on applies these; it does not ask again.
///
/// Each event carries everything a reader needs to apply it: no event
/// means "something changed, read again". Who is sent an event is who may
/// read the same rows from the query service: the bridge's terms, its
/// coins and its batches are everybody's; a deposit and a withdrawal are
/// their owner's and nobody else's.
///
/// Hashes and addresses are bytes (32 and 20). Amounts are units of the
/// coin they name (`token`: the coin's token; a unit of ETH is 10 gwei, a
/// unit of another coin is what its `places` say).
///
/// WHAT THE BRIDGE HOLDS FOR AN ACCOUNT is not said here: it is a row of
/// the token service (`<token>.<account>.16`), which the account itself
/// may take from without the bridge being called. So is what the treasury
/// and a proof's publisher are paid, and so is a coin's NAME (the token
/// service's, set by the `eth` account). The token service says its
/// changes; a reader asks the wallet's plugin.
///
/// WHAT IS REMOVED IS NOT SAID. A credited deposit, a finished request and
/// a settled batch are removed 548 days after they were credited, finished
/// or settled (the service's own text says how); no event says so. A
/// reader that has followed the events for that long holds rows a new
/// reader is no longer answered, and nothing else differs.
pub mod ui {
    use psibase::AccountNumber;
    use psio::pssz::BoundedList;

    /// The most payments one batch has.
    pub const MAX_PAYMENTS: usize = 32;

    /// The most bytes of each event's data: every list at its bound, every
    /// optional member present. (A test packs each; an event's data may be
    /// 2,048 bytes.)
    pub const MAX_TERMS_DATA: usize = 150;
    pub const MAX_COIN_DATA: usize = 43;
    pub const MAX_CREDITED_DATA: usize = 101;
    pub const MAX_REQUEST_DATA: usize = 83;
    pub const MAX_BATCH_DATA: usize = 1346;

    /// A withdrawal's `status` (the `Request` row's, and
    /// [`BridgeUi::Request`]'s).
    pub mod status {
        /// Waiting for the next batch: its owner may still cancel it.
        pub const QUEUED: u8 = 0;
        /// In a batch: the bridge fixed the payment the vault is to make.
        pub const IN_BATCH: u8 = 1;
        /// The vault's execution of its batch is proven: paid on Ethereum
        /// (or kept by the vault for its receiver to collect).
        pub const PAID: u8 = 2;
        /// Cancelled: what was locked for it is held for its owner again.
        pub const CANCELLED: u8 = 3;
    }

    /// A batch's `status` (the `Batch` row's, and [`BridgeUi::Batch`]'s).
    pub mod batch_status {
        /// Made: being signed, or signed and not yet proven executed.
        pub const OUTSTANDING: u8 = 0;
        /// The vault's execution of it is proven: settled.
        pub const SETTLED: u8 = 1;
    }

    /// One payment of a batch, as Ethereum sees it: `units` of the coin
    /// `token` to the Ethereum address `receiver`. (Not the request it
    /// pays, nor whose: that is its owner's to know.)
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Payment {
        pub token: u32,
        pub receiver: [u8; 20],
        pub units: u64,
    }

    #[psibase::ui_events]
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum BridgeUi {
        /// THE BRIDGE'S TERMS ARE NOW THESE: it was set up and bound to
        /// its vault (`init`), another fee was announced (`setDepFees`),
        /// or an announced fee began to apply (said by the first deposit
        /// from that time on, or by `setDepFees`). To
        /// everybody. `chain_id` and `vault`: the Ethereum network and the
        /// vault's address there. `fee_bps`: the share of a deposit kept
        /// as its fee, in hundredths of a percent, of which
        /// `publisher_bps` hundredths of a percent go to whoever published
        /// the deposit's proof and the rest to `treasury`. A fee that was
        /// announced: `next_fee_bps` and `next_publisher_bps`, for every
        /// deposit proven from `next_fee_at` on (this chain's time,
        /// seconds since 1970); none announced: the same two shares, and
        /// `next_fee_at` is 0.
        /// `withdrawal_fee`: what a withdrawal of ETH costs, in units of
        /// ETH (a withdrawal of another coin costs nothing here).
        /// `batch_size`: how many queued withdrawals make a batch at once.
        /// The three signers of the vault, two of whom must sign a batch:
        /// signer `i` is `provider_i`'s key, whose Ethereum address is
        /// `signer_i`. A reader holds these as the bridge's terms, whole.
        #[bit(0)]
        Terms {
            chain_id: u64,
            vault: [u8; 20],
            paused: bool,
            fee_bps: u16,
            publisher_bps: u16,
            next_fee_bps: u16,
            next_publisher_bps: u16,
            next_fee_at: u64,
            withdrawal_fee: u64,
            batch_size: u32,
            treasury: AccountNumber,
            provider_0: AccountNumber,
            signer_0: [u8; 20],
            provider_1: AccountNumber,
            signer_1: [u8; 20],
            provider_2: AccountNumber,
            signer_2: [u8; 20],
        },
        /// THE COIN `token` IS NOW THIS, whole: registered (`init` for
        /// ETH, `register` for another coin), or one of its counts changed
        /// (`deposit`, `withdraw`, `cancel`, `complete`). To everybody.
        /// `contract`: the coin's contract on Ethereum (all zeros: ETH).
        /// `decimals`: what the contract said when the vault registered
        /// it; `places`: the decimal places of a unit here (the token's
        /// precision). `reserve` units are in the vault, `locked` of them
        /// for withdrawals asked for and not yet paid. A reader replaces
        /// what it holds of the coin, or adds it to the coins.
        #[bit(1)]
        Coin {
            token: u32,
            contract: [u8; 20],
            decimals: u8,
            places: u8,
            reserve: u64,
            locked: u64,
        },
        /// A DEPOSIT TO THE VAULT FOR `owner` WAS PROVEN AND CREDITED
        /// (`deposit`): the vault's deposit `id` of `amount` units of the
        /// coin `token`, of which `credited` are now held for the account
        /// and `fee` were kept (`bounty` of the fee went to `publisher`,
        /// who published the proof), proven in the Ethereum block `block`
        /// and credited at `time` (seconds since 1970). To that account
        /// only. A reader puts it first among the account's deposits.
        #[bit(2)]
        Credited {
            owner: AccountNumber,
            id: u64,
            token: u32,
            amount: u64,
            credited: u64,
            fee: u64,
            bounty: u64,
            publisher: AccountNumber,
            block: [u8; 32],
            time: u64,
        },
        /// `owner`'S WITHDRAWAL `id` IS NOW THIS, whole: asked for
        /// (`withdraw`: [`status::QUEUED`]), cancelled (`cancel`:
        /// [`status::CANCELLED`]), put into `batch` (`makeBatch`:
        /// [`status::IN_BATCH`]), or paid (`complete`: [`status::PAID`]).
        /// `amount` units of the coin `token` to the Ethereum address
        /// `receiver`, for the `fee` (units of the same coin), asked at
        /// `created` and paid or cancelled at `finished` (seconds since
        /// 1970; zero while it is neither). To that account only. A
        /// reader replaces what it holds of the request, or puts it first
        /// among the account's withdrawals.
        #[bit(3)]
        Request {
            owner: AccountNumber,
            id: u64,
            token: u32,
            receiver: [u8; 20],
            amount: u64,
            fee: u64,
            created: u64,
            finished: u64,
            status: u8,
            batch: Option<u64>,
        },
        /// THE BATCH `nonce` IS NOW THIS, whole: made (`makeBatch`), a
        /// signature of it gathered (`gather`), or its execution by the
        /// vault proven (`complete`: [`batch_status::SETTLED`], in the
        /// Ethereum block `block`, which is all zeros before). To
        /// everybody: a batch is what the vault is asked to pay, public on
        /// Ethereum. `digest`: what its signers sign. `payments`: what it
        /// pays, in the vault's order. `gathered`: bit `i` is set when
        /// signer `i`'s signature is gathered. `signatures`: once two are
        /// gathered, the two the vault is called with, in the order it
        /// asks for (65 bytes each: r, s and v); none before. With the
        /// contract of each payment's coin this is the whole of the call
        /// that executes the batch. `made` and `settled`: seconds since
        /// 1970 (`settled`: zero while it is outstanding). A reader
        /// replaces what it holds of the batch, or puts it first among the
        /// batches; while its status is [`batch_status::OUTSTANDING`] it
        /// is the bridge's one outstanding batch, and once it is settled
        /// there is none.
        #[bit(4)]
        Batch {
            nonce: u64,
            status: u8,
            gathered: u8,
            made: u64,
            settled: u64,
            block: [u8; 32],
            digest: [u8; 32],
            payments: BoundedList<Payment, MAX_PAYMENTS>,
            signatures: BoundedList<[u8; 65], 2>,
        },
    }
}
use ui::BridgeUi;
#[psibase::service_tables]
pub mod tables {
    use super::*;
    /// The bridge's terms and counters. (What is in the vault, owed and
    /// locked is each coin's own: [`Coin`].)
    #[table(name = "ConfigTable", index = 0)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Config {
        pub chain_id: u64,
        pub deployment: Hash,
        pub vault: EthAddress,
        pub code_hash: Hash,
        pub treasury: AccountNumber,
        /// The share of a deposit kept as its fee, and the share of that
        /// fee paid to whoever proved the deposit, in hundredths of a
        /// percent.
        pub fee_bps: u16,
        pub publisher_bps: u16,
        /// A FEE THAT WAS ANNOUNCED (`setDepFees`): these two shares, for
        /// every deposit proven from `next_fee_at` on. None announced:
        /// the two shares above, and 0. An announced fee whose time has
        /// come is made the fee, and said, by the first deposit from then
        /// on: no row changes because time passed.
        pub next_fee_bps: u16,
        pub next_publisher_bps: u16,
        pub next_fee_at: u64,
        /// What a withdrawal of ETH costs, in units of ETH. A withdrawal
        /// of another coin costs nothing, and no action sets a fee for one.
        pub withdrawal_fee: u64,
        pub batch_size: u32,
        pub next_request: u64,
        pub next_batch: u64,
        pub active: Option<u64>,
        pub paused: bool,
    }
    impl Config {
        #[primary_key]
        fn pk(&self) {}
    }
    #[table(name = "CustodyTable", index = 1)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Custody {
        #[primary_key]
        pub index: u8,
        pub key: u32,
        pub provider: AccountNumber,
        /// The key, compressed, in hex: the signing app's own form (empty
        /// until `init`).
        pub public: String,
        /// Its Ethereum address (all zeros until `init`).
        pub address: EthAddress,
    }
    /// A credited deposit: history, kept [`RETENTION_SECONDS`] from `time`.
    #[table(name = "DepositTable", index = 2)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Deposit {
        #[primary_key]
        pub id: u64,
        pub owner: AccountNumber,
        /// The coin's token.
        pub token: u32,
        pub amount: u64,
        pub credited: u64,
        pub fee: u64,
        pub bounty: u64,
        pub publisher: AccountNumber,
        pub block: Hash,
        pub transaction_index: u64,
        pub log_index: u32,
        /// When it was credited: this chain's time, seconds since 1970.
        pub time: u64,
    }
    impl Deposit {
        #[secondary_key(1)]
        fn by_owner(&self) -> (AccountNumber, u64) {
            (self.owner, self.id)
        }
        #[secondary_key(2)]
        fn by_time(&self) -> (u64, u64) {
            (self.time, self.id)
        }
    }
    /// A withdrawal: open while it is queued or in a batch; history once
    /// it is paid or cancelled, kept [`RETENTION_SECONDS`] from `finished`.
    #[table(name = "RequestTable", index = 3)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Request {
        #[primary_key]
        pub id: u64,
        pub owner: AccountNumber,
        /// The coin's token.
        pub token: u32,
        pub receiver: EthAddress,
        pub amount: u64,
        /// In units of the same coin (zero for every coin but ETH).
        pub fee: u64,
        pub created: u64,
        /// When it was paid or cancelled; zero while it is open.
        pub finished: u64,
        pub status: u8,
        pub batch: Option<u64>,
    }
    impl Request {
        #[secondary_key(1)]
        fn by_status(&self) -> (u8, u64) {
            (self.status, self.id)
        }
        #[secondary_key(2)]
        fn by_owner(&self) -> (AccountNumber, u64) {
            (self.owner, self.id)
        }
        #[secondary_key(3)]
        fn by_finished(&self) -> (u64, u64) {
            (self.finished, self.id)
        }
    }
    /// One payment of a batch: `units` of the coin `token` to the Ethereum
    /// address `receiver`, for the withdrawal `request`.
    #[derive(
        Clone,
        Debug,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Paid {
        pub request: u64,
        pub token: u32,
        pub receiver: EthAddress,
        pub units: u64,
    }
    /// A batch: outstanding until the vault's execution of it is proven;
    /// history then, kept [`RETENTION_SECONDS`] from `settled`.
    #[table(name = "BatchTable", index = 4)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Batch {
        #[primary_key]
        pub nonce: u64,
        /// What it pays, in the vault's order: at most 32.
        pub payments: Vec<Paid>,
        pub payments_hash: Hash,
        pub digest: Hash,
        /// The signing app's request of each of the three signers.
        pub signing_requests: Vec<u64>,
        /// Each signer's signature as the vault reads it (65 bytes), or
        /// nothing while it is not gathered.
        pub signatures: Vec<Vec<u8>>,
        pub status: u8,
        /// The Ethereum block its execution was proven in (zeros before).
        pub block: Hash,
        pub made: u64,
        /// When it was settled; zero while it is outstanding.
        pub settled: u64,
    }
    impl Batch {
        #[secondary_key(1)]
        fn by_settled(&self) -> (u64, u64) {
            (self.settled, self.nonce)
        }
    }
    /// A coin: ETH, or an ERC20 contract the vault registered.
    #[table(name = "CoinTable", index = 5)]
    #[derive(
        Clone,
        Debug,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Coin {
        /// The coin's token here.
        #[primary_key]
        pub token: u32,
        /// The coin's contract on Ethereum; all zeros: ETH.
        pub contract: EthAddress,
        /// What the contract said when the vault registered it.
        pub decimals: u8,
        /// The decimal places of a unit here: the token's precision.
        pub places: u8,
        /// Units in the vault, as its proven deposits and batches say.
        pub reserve: u64,
        /// Units the bridge owes: always the reserve.
        pub liability: u64,
        /// Units locked for withdrawals asked for and not yet paid: the
        /// bridge's own balance of the token.
        pub locked: u64,
    }
    impl Coin {
        #[secondary_key(1)]
        fn by_contract(&self) -> EthAddress {
            self.contract
        }
    }
    /// WHICH DEPOSITS WERE CREDITED: one bit for each of the vault's
    /// deposit numbers, [`CREDITED_PER_ROW`] numbers to a row (`page`: the
    /// number divided by that; bit `n` of `bits`, from the low bit of its
    /// first byte, is the deposit `page * 256 + n`). Apart from the
    /// history, and never removed: a deposit whose [`Deposit`] row is long
    /// gone is still credited once. 40 bytes a row: a million deposits are
    /// 3,907 rows, 156,280 bytes.
    #[table(name = "CreditedTable", index = 6)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Credited {
        #[primary_key]
        pub page: u64,
        pub bits: [u8; 32],
    }
}
pub use tables::*;
fn must<T>(r: eth::Result<T>) -> T {
    ethrelay::must(r)
}
fn plus(a: u64, b: u64) -> u64 {
    a.checked_add(b).expect("ETH accounting overflow")
}
pub fn config() -> Config {
    ConfigTable::read()
        .get_index_pk()
        .get(&())
        .expect("ETH bridge not initialized")
}
/// The coin whose token is `token`.
pub fn coin(token: u32) -> Coin {
    CoinTable::read()
        .get_index_pk()
        .get(&token)
        .expect("Unknown ETH bridge coin")
}
/// The coin whose contract is `contract`, if the bridge has it.
pub fn coin_of(contract: &EthAddress) -> Option<Coin> {
    CoinTable::read().get_index_by_contract().get(contract)
}
/// ONE COIN'S COUNTS HOLD, or the action stops: what the bridge owes of it
/// is what is in the vault, the bridge's own balance of its token is the
/// locked allowances and nothing else, and no more of its token exists
/// than the bridge owes. Asked of every coin an action changed, before its
/// row is kept.
fn audit(c: &Coin) {
    assert_eq!(c.reserve, c.liability, "ETH reserve/liability mismatch");
    assert_eq!(
        Tokens::call().getBalance(c.token, SERVICE).value,
        c.locked,
        "ETH withdrawal escrow mismatch"
    );
    let t = Tokens::call().getToken(c.token).expect("ETH bridge token");
    assert!(
        t.issued - t.retired <= c.liability,
        "Unbacked ETH token supply"
    );
}
/// Says the bridge's terms, to everybody.
fn say_terms(c: &Config) {
    let signer = |index: u8| {
        let custody = CustodyTable::read().get_index_pk().get(&index).unwrap();
        (custody.provider, custody.address)
    };
    let (provider_0, signer_0) = signer(0);
    let (provider_1, signer_1) = signer(1);
    let (provider_2, signer_2) = signer(2);
    BridgeUi::Terms {
        chain_id: c.chain_id,
        vault: c.vault,
        paused: c.paused,
        fee_bps: c.fee_bps,
        publisher_bps: c.publisher_bps,
        next_fee_bps: c.next_fee_bps,
        next_publisher_bps: c.next_publisher_bps,
        next_fee_at: c.next_fee_at,
        withdrawal_fee: c.withdrawal_fee,
        batch_size: c.batch_size,
        treasury: c.treasury,
        provider_0,
        signer_0,
        provider_1,
        signer_1,
        provider_2,
        signer_2,
    }
    .emit_public();
}
/// Says a coin as it is now, to everybody.
fn say_coin(c: &Coin) {
    BridgeUi::Coin {
        token: c.token,
        contract: c.contract,
        decimals: c.decimals,
        places: c.places,
        reserve: c.reserve,
        locked: c.locked,
    }
    .emit_public();
}
/// THE COINS AN ACTION CHANGES: each is read once, and at the action's end
/// each is audited, kept, and said where what an event says of it changed.
/// (At most one coin for each payment of a batch: 32.)
struct Coins(Vec<(Coin, Coin)>);
impl Coins {
    fn of(&mut self, token: u32) -> &mut Coin {
        let at = match self.0.iter().position(|(_, now)| now.token == token) {
            Some(at) => at,
            None => {
                let row = coin(token);
                self.0.push((row.clone(), row));
                self.0.len() - 1
            }
        };
        &mut self.0[at].1
    }
    fn keep(self) {
        for (before, now) in self.0 {
            audit(&now);
            CoinTable::read_write().put(&now).unwrap();
            if (before.reserve, before.locked) != (now.reserve, now.locked) {
                say_coin(&now);
            }
        }
    }
}
/// Says a deposit that was credited, to its owner.
fn say_credited(d: &Deposit) {
    BridgeUi::Credited {
        owner: d.owner,
        id: d.id,
        token: d.token,
        amount: d.amount,
        credited: d.credited,
        fee: d.fee,
        bounty: d.bounty,
        publisher: d.publisher,
        block: d.block,
        time: d.time,
    }
    .emit(&[d.owner]);
}
/// Says a withdrawal as it is now, to its owner.
fn say_request(r: &Request) {
    BridgeUi::Request {
        owner: r.owner,
        id: r.id,
        token: r.token,
        receiver: r.receiver,
        amount: r.amount,
        fee: r.fee,
        created: r.created,
        finished: r.finished,
        status: r.status,
        batch: r.batch,
    }
    .emit(&[r.owner]);
}
/// The two signatures a batch's call is made with, in the order the vault
/// asks for (by signer address), once two are gathered; none before.
pub fn call_signatures(b: &Batch, signers: &[EthAddress; 3]) -> Vec<[u8; 65]> {
    let mut ready: Vec<(EthAddress, [u8; 65])> = b
        .signatures
        .iter()
        .enumerate()
        .filter_map(|(i, s)| Some((signers[i], <[u8; 65]>::try_from(s.as_slice()).ok()?)))
        .collect();
    if ready.len() < 2 {
        return vec![];
    }
    ready.sort_by(|a, b| a.0.cmp(&b.0));
    ready[..2].iter().map(|s| s.1).collect()
}
/// The data of the call that executes a batch on the vault, once two
/// signatures are gathered; nothing before. (Reads each payment's coin: at
/// most 32 rows.)
pub fn call_of(b: &Batch) -> Vec<u8> {
    let signatures = call_signatures(b, &signers());
    if signatures.len() < 2 {
        return vec![];
    }
    let payments: Vec<_> = b
        .payments
        .iter()
        .map(|p| bridge::Payment {
            request: p.request,
            coin: coin(p.token).contract,
            receiver: p.receiver,
            units: p.units,
        })
        .collect();
    must(bridge::calldata(b.nonce, &payments, &signatures))
}
/// The Ethereum addresses of the three signers.
pub fn signers() -> [EthAddress; 3] {
    [0, 1, 2].map(|index: u8| {
        CustodyTable::read()
            .get_index_pk()
            .get(&index)
            .expect("ETH bridge not initialized")
            .address
    })
}
/// Says a batch as it is now, to everybody.
fn say_batch(b: &Batch) {
    BridgeUi::Batch {
        nonce: b.nonce,
        status: b.status,
        gathered: b
            .signatures
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.is_empty())
            .fold(0, |bits, (i, _)| bits | 1 << i),
        made: b.made,
        settled: b.settled,
        block: b.block,
        digest: b.digest,
        payments: psio::pssz::BoundedList(
            b.payments
                .iter()
                .map(|p| ui::Payment {
                    token: p.token,
                    receiver: p.receiver,
                    units: p.units,
                })
                .collect(),
        ),
        signatures: psio::pssz::BoundedList(call_signatures(b, &signers())),
    }
    .emit_public();
}
/// AN ANNOUNCED FEE WHOSE TIME HAS COME IS MADE THE FEE, in `c`; says
/// whether it changed `c` (its caller keeps and says the terms). Asked by
/// `deposit`, which is where a fee is taken, and by `setDepFees` before it
/// announces another.
fn fee_due(c: &mut Config) -> bool {
    let due = c.next_fee_at != 0 && c.next_fee_at <= now();
    if due {
        c.fee_bps = c.next_fee_bps;
        c.publisher_bps = c.next_publisher_bps;
        c.next_fee_at = 0;
    }
    due
}
/// The bridge's terms, for an action that needs Ethereum: not paused, and
/// the relay is live.
fn live() -> Config {
    let c = config();
    assert!(!c.paused, "ETH bridge paused");
    let _ = ethrelay::Wrapper::call().assertLive();
    c
}
/// Pays `n` of a coin's token out of the bridge's own balance into what it
/// holds for `owner`: it lands whatever `owner` has said about the token,
/// and is theirs to withdraw.
fn credit(token: u32, owner: AccountNumber, n: u64, memo: &str) {
    if n > 0 {
        Tokens::call().transfer(
            token,
            Address::own(SERVICE),
            held_for(owner),
            n.into(),
            memo.into(),
            vec![],
            tokens::TransferFlags::NONE,
            tokens::Terms::NONE,
        );
    }
}
/// A log this transaction carries the validator's claim of (it was proven
/// to be in a receipt of the root the fact names).
fn claimed(fact: &str) -> eth::ReceiptFact {
    let eth::Fact::Receipt(f) = ethrelay::evidence(fact) else {
        panic!("Receipt evidence required")
    };
    f
}
/// That root is the receipts root of `block`, a block the live relay holds
/// as final.
fn anchored(block: &str, f: &eth::ReceiptFact) -> Hash {
    let h = ethrelay::Wrapper::call().check(block.into());
    assert_eq!(
        h.receipts_root, f.receipts_root,
        "Receipt does not belong to authenticated Ethereum block"
    );
    must(eth::bytes::<32>(block))
}
fn receipt(block: &str, fact: &str) -> (eth::ReceiptFact, Hash) {
    let f = claimed(fact);
    let block = anchored(block, &f);
    (f, block)
}
/// Whether the vault's deposit `id` was credited.
pub fn is_credited(id: u64) -> bool {
    let bit = (id % CREDITED_PER_ROW) as usize;
    CreditedTable::read()
        .get_index_pk()
        .get(&(id / CREDITED_PER_ROW))
        .is_some_and(|row| row.bits[bit / 8] & (1 << (bit % 8)) != 0)
}
fn set_credited(id: u64) {
    let (page, bit) = (id / CREDITED_PER_ROW, (id % CREDITED_PER_ROW) as usize);
    let table = CreditedTable::read_write();
    let mut row = table.get_index_pk().get(&page).unwrap_or(Credited {
        page,
        bits: [0; 32],
    });
    row.bits[bit / 8] |= 1 << (bit % 8);
    table.put(&row).unwrap();
}
/// This chain's time, in seconds since 1970.
fn now() -> u64 {
    ethrelay::now()
}
/// REMOVES EXPIRED HISTORY OF ONE KIND, oldest first: up to `most` rows
/// (never more than [`MAX_CLEAN`]) whose time is [`RETENTION_SECONDS`] or
/// more before `now`. A time of zero is a record that is still open (a
/// request not yet paid or cancelled, a batch not yet settled): it is
/// never removed. Says how many it removed; emits nothing.
macro_rules! prune {
    ($name:ident, $table:ident, $index:ident) => {
        fn $name(now: u64, most: u32) -> u32 {
            let Some(last) = now.checked_sub(RETENTION_SECONDS) else {
                return 0;
            };
            let table = $table::read_write();
            let expired: Vec<_> = table
                .$index()
                .range((1, 0)..=(last, u64::MAX))
                .take(most.min(MAX_CLEAN) as usize)
                .collect();
            for row in &expired {
                table.remove(row);
            }
            expired.len() as u32
        }
    };
}
prune!(prune_deposits, DepositTable, get_index_by_time);
prune!(prune_requests, RequestTable, get_index_by_finished);
prune!(prune_batches, BatchTable, get_index_by_settled);

// Runtime hash generated reproducibly from the pinned Solidity compiler.
pub const VAULT_CODE_HASH: &str = include_str!("../../offchain/contracts/runtime.keccak");
#[psibase::service(name = "eth", tables = "tables", ui_events = "crate::ui::BridgeUi")]
#[allow(non_snake_case)]
pub mod service {
    use super::*;
    use ui::{batch_status, status};
    #[action]
    fn requestKeys(providers: Vec<AccountNumber>) -> Vec<u32> {
        assert_eq!(get_sender(), Wrapper::SERVICE, "ETH key request authority");
        assert_eq!(providers.len(), 3, "Three ETH custody providers required");
        assert!(
            ConfigTable::read().get_index_pk().get(&()).is_none(),
            "ETH bridge already initialized"
        );
        let mut distinct = providers.clone();
        distinct.sort_by_key(|a| a.value);
        distinct.dedup();
        assert_eq!(distinct.len(), 3, "Independent ETH providers required");
        providers
            .into_iter()
            .enumerate()
            .map(|(i, provider)| {
                assert!(
                    CustodyTable::read()
                        .get_index_pk()
                        .get(&(i as u8))
                        .is_none(),
                    "Custody keys already requested"
                );
                let key = signing::Wrapper::call().newKey(provider);
                CustodyTable::read_write()
                    .put(&Custody {
                        index: i as u8,
                        key,
                        provider,
                        public: String::new(),
                        address: [0; 20],
                    })
                    .unwrap();
                key
            })
            .collect()
    }
    /// Sets the bridge up, once, for the vault at `vault` on the Ethereum
    /// network `chain_id`: the vault's account (its code is the reviewed
    /// runtime) and its `Configured` event (its identity `deployment`, the
    /// network, and its three signers, which are the bridge's own keys)
    /// are proven in the Ethereum block `block`. Makes ETH's coin, with
    /// the token named `eth`.
    #[action]
    fn init(
        chain_id: u64,
        deployment: Hash,
        vault: EthAddress,
        block: String,
        account_fact: String,
        configured_fact: String,
        treasury: AccountNumber,
        batch_size: u32,
        withdrawal_fee: u64,
    ) {
        assert_eq!(
            get_sender(),
            Wrapper::SERVICE,
            "ETH bridge initialization authority"
        );
        assert!(
            ConfigTable::read().get_index_pk().get(&()).is_none(),
            "ETH bridge already initialized"
        );
        assert!(
            chain_id > 0 && (1..=bridge::MAX_PAYMENTS as u32).contains(&batch_size),
            "ETH initialization policy"
        );
        assert_ne!(deployment, [0; 32], "ETH deployment identity required");
        assert_ne!(vault, [0; 20], "Zero Ethereum recipient");
        let h = ethrelay::Wrapper::call().check(block.clone());
        let eth::Fact::Account(a) = ethrelay::evidence(&account_fact) else {
            panic!("Vault account evidence required")
        };
        assert_eq!(
            (a.state_root, a.address),
            (h.state_root, eth::hex(vault)),
            "Vault account anchor mismatch"
        );
        assert_eq!(
            a.code_hash,
            VAULT_CODE_HASH.trim(),
            "Unreviewed ETH vault runtime"
        );
        let (f, _) = receipt(&block, &configured_fact);
        let (identity, chain, addresses) = must(bridge::configured(&f, &vault));
        assert_eq!(
            (identity, chain),
            (deployment, chain_id),
            "ETH vault deployment/network mismatch"
        );
        for i in 0..3u8 {
            let mut custody = CustodyTable::read()
                .get_index_pk()
                .get(&i)
                .expect("Request ETH custody keys first");
            let key = signing::Wrapper::call().getKey(custody.key);
            assert_eq!(
                (key.owner, key.provider),
                (Wrapper::SERVICE, custody.provider),
                "ETH signing key owner/provider mismatch"
            );
            custody.public = must(signing_core::child_public(&key.public_root, &[0, 0]));
            custody.address = must(bridge::public_address(&custody.public));
            assert_eq!(
                custody.address, addresses[i as usize],
                "Vault signer differs from bridge-owned key"
            );
            CustodyTable::read_write().put(&custody).unwrap();
        }
        let t = Tokens::call();
        // The bridge is the token's issuer, for good: it creates it, with
        // its name, and with every right over what others hold given up
        // (`GIVEN_UP`). It routes nothing of the token to itself; nobody
        // but the bridge puts the token into the bridge's own balance; and
        // the escrow it holds for each account.
        let token = t.createNamed(
            ETH_PLACES.try_into().unwrap(),
            u64::MAX.into(),
            GIVEN_UP,
            tokens::Proxies::NONE,
            psibase::services::token_types::TokenName::from_exact(TOKEN_NAME).unwrap(),
        );
        t.setState(token, tokens::STATE_REJECT);
        t.setOffer(token, HELD, Some(HELD_SETTINGS));
        // WHAT A WALLET SHOWS OF IT is registered with the token service,
        // once, here: what the token is, and the name of what the bridge
        // holds for an account (of every coin: the kind is one).
        t.describe(token, String::new(), DESCRIPTION.into(), String::new());
        t.nameKind(HELD.0, HELD_NAME.into());
        let c = Config {
            chain_id,
            deployment,
            vault,
            code_hash: must(eth::bytes::<32>(&a.code_hash)),
            treasury,
            fee_bps: DEPOSIT_FEE_BPS,
            publisher_bps: PROVER_SHARE_BPS,
            next_fee_bps: DEPOSIT_FEE_BPS,
            next_publisher_bps: PROVER_SHARE_BPS,
            next_fee_at: 0,
            withdrawal_fee,
            batch_size,
            next_request: 1,
            next_batch: 0,
            active: None,
            paused: false,
        };
        ConfigTable::read_write().put(&c).unwrap();
        let coin = Coin {
            token,
            contract: ETH,
            decimals: ETH_DECIMALS,
            places: ETH_PLACES,
            reserve: 0,
            liability: 0,
            locked: 0,
        };
        audit(&coin);
        CoinTable::read_write().put(&coin).unwrap();
        say_terms(&c);
        say_coin(&coin);
    }
    /// THE BRIDGE'S OWN ACCOUNT ANNOUNCES ANOTHER FEE ON DEPOSITS: of every
    /// deposit proven from a day from now on, `fee_bps` hundredths of a
    /// percent are kept (1% at most), of which `publisher_bps` hundredths
    /// of a percent go to whoever proved it. Until then the fee is as it
    /// was. A fee announced before and not yet applying is replaced, and
    /// the day begins again.
    #[action]
    fn setDepFees(fee_bps: u16, publisher_bps: u16) {
        assert_eq!(get_sender(), Wrapper::SERVICE, "ETH deposit fee authority");
        must(bridge::split(0, fee_bps, publisher_bps));
        let mut c = config();
        fee_due(&mut c);
        c.next_fee_bps = fee_bps;
        c.next_publisher_bps = publisher_bps;
        c.next_fee_at = plus(now(), FEE_NOTICE_SECONDS);
        ConfigTable::read_write().put(&c).unwrap();
        say_terms(&c);
    }
    /// A COIN THE VAULT REGISTERED BECOMES A COIN OF THE BRIDGE: anyone
    /// proves the vault's `Registered` event (in the Ethereum block
    /// `block`), once for each coin. Makes the coin's token, with the
    /// places the vault fixed as its precision and NO NAME (the `eth`
    /// account names it, once, with the token service's `setName`), says
    /// what it is to the token service (the contract's address:
    /// [`coin_description`]), and answers the token's number.
    #[action]
    fn register(block: String, fact_json: String) -> u32 {
        let c = live();
        let (f, _) = receipt(&block, &fact_json);
        let r = must(bridge::registered(&f, &c.vault));
        assert!(
            coin_of(&r.coin).is_none(),
            "ETH bridge coin already registered"
        );
        let t = Tokens::call();
        // As ETH's token, less the name.
        let token = t.createWith(
            r.places.try_into().unwrap(),
            u64::MAX.into(),
            GIVEN_UP,
            tokens::Proxies::NONE,
        );
        t.setState(token, tokens::STATE_REJECT);
        t.setOffer(token, HELD, Some(HELD_SETTINGS));
        // What a wallet shows of it until the `eth` account says more:
        // the contract it stands for.
        t.describe(
            token,
            String::new(),
            coin_description(&r.coin),
            String::new(),
        );
        let coin = Coin {
            token,
            contract: r.coin,
            decimals: r.decimals,
            places: r.places,
            reserve: 0,
            liability: 0,
            locked: 0,
        };
        audit(&coin);
        CoinTable::read_write().put(&coin).unwrap();
        say_coin(&coin);
        token
    }
    /// A DEPOSIT TO THE VAULT IS CREDITED, once: anyone proves the vault's
    /// `Deposit` event (in the Ethereum block `block`). Mints its units of
    /// the coin's token; all but the fee are then held for the account the
    /// deposit names, and the fee is the treasury's and the publisher's.
    #[action]
    fn deposit(block: String, fact_json: String) {
        let mut c = config();
        assert!(!c.paused, "ETH bridge paused");
        // (Asked before the relay is: a deposit that was credited is
        // refused in these words whatever else is the matter.)
        let f = claimed(&fact_json);
        let d = must(bridge::deposit(&f, &c.vault));
        assert!(!is_credited(d.id), "ETH deposit already credited");
        let _ = ethrelay::Wrapper::call().assertLive();
        let block = anchored(&block, &f);
        let mut coins = Coins(vec![]);
        let token = coin_of(&d.coin)
            .expect("ETH bridge coin not registered: prove its registration first")
            .token;
        let coin = coins.of(token);
        let owner = AccountNumber::new(d.owner);
        // (An announced fee whose time has come is the fee from here on:
        // kept and said once, by the first deposit that finds it so.)
        if fee_due(&mut c) {
            ConfigTable::read_write().put(&c).unwrap();
            say_terms(&c);
        }
        let (net, treasury, bounty) = must(bridge::split(d.units, c.fee_bps, c.publisher_bps));
        coin.reserve = plus(coin.reserve, d.units);
        coin.liability = plus(coin.liability, d.units);
        Tokens::call().mint(token, d.units.into(), "Proven ETH vault deposit".into());
        credit(token, owner, net, "ETH deposit net of fee");
        credit(token, c.treasury, treasury, "ETH deposit service fee");
        credit(token, get_sender(), bounty, "ETH deposit proof bounty");
        let time = now();
        let deposit = Deposit {
            id: d.id,
            owner,
            token,
            amount: d.units,
            credited: net,
            fee: d.units - net,
            bounty,
            publisher: get_sender(),
            block,
            transaction_index: f.transaction_index,
            log_index: f.log_index,
            time,
        };
        set_credited(d.id);
        DepositTable::read_write().put(&deposit).unwrap();
        prune_deposits(time, PRUNE_PER_RECORD);
        say_credited(&deposit);
        coins.keep();
    }
    /// Asks for `amount` units of the coin `token` to be paid to the
    /// Ethereum address `receiver`, and answers the request's number. The
    /// amount (and, for ETH, the bridge's fee) is taken out of what the
    /// bridge holds for the sender and locked.
    #[action]
    fn withdraw(token: u32, receiver: EthAddress, amount: u64) -> u64 {
        let mut c = live();
        let mut coins = Coins(vec![]);
        let coin = coins.of(token);
        assert_ne!(receiver, [0; 20], "Zero Ethereum recipient");
        assert_ne!(receiver, c.vault, "Use an external ETH recipient");
        assert!(amount > 0, "Empty ETH withdrawal");
        // The bridge's flat fee is in units of ETH and is charged on a
        // withdrawal of ETH only.
        let fee = if coin.contract == ETH {
            c.withdrawal_fee
        } else {
            0
        };
        let locked = plus(amount, fee);
        // Taken here, in the action that records the lock, out of what the
        // sender put up with the bridge: it fails if that is not enough.
        Tokens::call().transfer(
            token,
            held_for(get_sender()),
            Address::own(SERVICE),
            locked.into(),
            "ETH withdrawal authorization".into(),
            vec![],
            tokens::TransferFlags::NONE,
            tokens::Terms::NONE,
        );
        coin.locked = plus(coin.locked, locked);
        let id = c.next_request;
        c.next_request = plus(id, 1);
        let request = Request {
            id,
            owner: get_sender(),
            token,
            receiver,
            amount,
            fee,
            created: now(),
            finished: 0,
            status: status::QUEUED,
            batch: None,
        };
        RequestTable::read_write().put(&request).unwrap();
        ConfigTable::read_write().put(&c).unwrap();
        say_request(&request);
        coins.keep();
        id
    }
    #[action]
    fn cancel(request: u64) {
        let mut r = RequestTable::read()
            .get_index_pk()
            .get(&request)
            .expect("Unknown ETH request");
        assert_eq!(r.owner, get_sender(), "ETH request owner required");
        assert_eq!(
            r.status,
            status::QUEUED,
            "Committed ETH withdrawal cannot be cancelled"
        );
        let mut coins = Coins(vec![]);
        let coin = coins.of(r.token);
        let locked = plus(r.amount, r.fee);
        credit(r.token, r.owner, locked, "Cancelled queued ETH withdrawal");
        coin.locked -= locked;
        r.status = status::CANCELLED;
        r.finished = now();
        RequestTable::read_write().put(&r).unwrap();
        prune_requests(r.finished, PRUNE_PER_RECORD);
        say_request(&r);
        coins.keep();
    }
    /// Makes the next batch of the first `batch_size` queued requests,
    /// whatever their coins: at once when there are that many, and of
    /// fewer once the oldest has waited five minutes.
    #[action]
    fn makeBatch() -> u64 {
        let mut c = live();
        assert!(c.active.is_none(), "Prior ETH batch must finalize first");
        // (At most `batch_size` rows, which is at most 32.)
        let requests: Vec<_> = RequestTable::read()
            .get_index_by_status()
            .range((status::QUEUED, 0)..=(status::QUEUED, u64::MAX))
            .take(c.batch_size as usize)
            .collect();
        assert!(!requests.is_empty(), "No queued ETH withdrawals");
        let time = now();
        assert!(
            requests.len() == c.batch_size as usize || time >= plus(requests[0].created, 300),
            "ETH batch waits five minutes or request threshold"
        );
        // The coins of the batch: each is audited before the vault is
        // asked to pay anything of it. (No count of a coin changes here.)
        let mut coins = Coins(vec![]);
        let payments: Vec<_> = requests
            .iter()
            .map(|r| bridge::Payment {
                request: r.id,
                coin: coins.of(r.token).contract,
                receiver: r.receiver,
                units: r.amount,
            })
            .collect();
        let nonce = c.next_batch;
        assert!(nonce < u64::MAX, "ETH batch nonce exhausted");
        let digest = must(bridge::digest(
            c.chain_id,
            &c.vault,
            &c.deployment,
            nonce,
            &payments,
        ));
        let mut signing_requests = vec![];
        for i in 0..3u8 {
            let key = CustodyTable::read().get_index_pk().get(&i).unwrap();
            signing_requests.push(signing::Wrapper::call().requestHash(
                key.key,
                vec![0, 0],
                eth::hex(digest),
            ));
        }
        for mut r in requests.clone() {
            r.status = status::IN_BATCH;
            r.batch = Some(nonce);
            RequestTable::read_write().put(&r).unwrap();
            say_request(&r);
        }
        let batch = Batch {
            nonce,
            payments: requests
                .iter()
                .map(|r| Paid {
                    request: r.id,
                    token: r.token,
                    receiver: r.receiver,
                    units: r.amount,
                })
                .collect(),
            payments_hash: must(bridge::payments_hash(&payments)),
            digest,
            signing_requests,
            signatures: vec![vec![]; 3],
            status: batch_status::OUTSTANDING,
            block: [0; 32],
            made: time,
            settled: 0,
        };
        BatchTable::read_write().put(&batch).unwrap();
        say_batch(&batch);
        c.active = Some(nonce);
        ConfigTable::read_write().put(&c).unwrap();
        coins.keep();
        nonce
    }
    #[action]
    fn gather(batch: u64, signer: u8) {
        live();
        assert!(signer < 3, "ETH signer index");
        let mut b = BatchTable::read()
            .get_index_pk()
            .get(&batch)
            .expect("Unknown ETH batch");
        assert_eq!(
            b.status,
            batch_status::OUTSTANDING,
            "ETH batch already finalized"
        );
        let key = CustodyTable::read().get_index_pk().get(&signer).unwrap();
        let r = signing::Wrapper::call().getRequest(b.signing_requests[signer as usize]);
        assert!(
            r.complete
                && r.key == key.key
                && r.path == vec![0, 0]
                && r.public_key == key.public
                && r.hash == eth::hex(b.digest),
            "ETH signature request binding"
        );
        b.signatures[signer as usize] =
            must(bridge::recoverable(&key.public, &b.digest, &r.signature)).to_vec();
        BatchTable::read_write().put(&b).unwrap();
        // (No coin's count changed: no coin is said.)
        say_batch(&b);
    }
    /// A BATCH IS SETTLED: anyone proves the vault's `BatchExecuted` event
    /// of its number and its payments' hash (in the Ethereum block
    /// `block`). Each request's units of its own coin are burned, and the
    /// request is PAID: the vault sent its payment, or keeps it for its
    /// receiver to collect there (`claimFor`), which the bridge has no
    /// further part in.
    #[action]
    fn complete(batch: u64, block: String, fact_json: String) {
        let mut c = live();
        let mut b = BatchTable::read()
            .get_index_pk()
            .get(&batch)
            .expect("Unknown ETH batch");
        assert_eq!(
            b.status,
            batch_status::OUTSTANDING,
            "ETH batch already completed"
        );
        assert_eq!(c.active, Some(batch), "ETH batch nonce mismatch");
        let (f, block) = receipt(&block, &fact_json);
        let (nonce, hash) = must(bridge::completed(&f, &c.vault));
        assert_eq!(
            (nonce, hash),
            (batch, b.payments_hash),
            "ETH vault executed different payments"
        );
        let time = now();
        let mut coins = Coins(vec![]);
        // (At most 32 payments.)
        for p in &b.payments {
            let mut r = RequestTable::read().get_index_pk().get(&p.request).unwrap();
            assert_eq!(
                (r.status, r.batch, r.token, r.amount),
                (status::IN_BATCH, Some(batch), p.token, p.units),
                "ETH withdrawal reservation mismatch"
            );
            let coin = coins.of(r.token);
            Tokens::call().burn(
                r.token,
                r.amount.into(),
                "Finalized ETH allocated to recipient".into(),
            );
            credit(r.token, c.treasury, r.fee, "ETH withdrawal service fee");
            coin.locked -= plus(r.amount, r.fee);
            coin.reserve -= r.amount;
            coin.liability -= r.amount;
            r.status = status::PAID;
            r.finished = time;
            RequestTable::read_write().put(&r).unwrap();
            prune_requests(time, PRUNE_PER_RECORD);
            say_request(&r);
        }
        c.active = None;
        c.next_batch = plus(batch, 1);
        ConfigTable::read_write().put(&c).unwrap();
        b.status = batch_status::SETTLED;
        b.block = block;
        b.settled = time;
        BatchTable::read_write().put(&b).unwrap();
        prune_batches(time, PRUNE_PER_RECORD);
        say_batch(&b);
        coins.keep();
    }
    /// Permissionless relay coordination under this app's native wallet namespace.
    #[action]
    fn relay(fact_json: String, child: Option<String>) {
        match ethrelay::evidence(&fact_json) {
            eth::Fact::Update(_) => {
                assert!(child.is_none(), "Unexpected relay child");
                ethrelay::Wrapper::call().update(fact_json);
            }
            eth::Fact::Header(_) => ethrelay::Wrapper::call()
                .backfill(child.expect("Authenticated child required"), fact_json),
            _ => panic!("Unsupported relay evidence"),
        }
    }
    /// REMOVES EXPIRED HISTORY: up to `n` records (never more than
    /// [`MAX_CLEAN`]) of credited deposits, then finished requests, then
    /// settled batches, each kind oldest first, that are older than
    /// [`RETENTION_SECONDS`]. Anyone may call it, at any time; it answers
    /// how many it removed, and says nothing else.
    #[action]
    fn clean(n: u32) -> u32 {
        let (time, most) = (now(), n.min(MAX_CLEAN));
        let mut removed = prune_deposits(time, most);
        removed += prune_requests(time, most - removed);
        removed += prune_batches(time, most - removed);
        removed
    }

    #[action]
    fn getState() -> Config {
        config()
    }
    /// The coin whose token is `token`, or none.
    #[action]
    fn getCoin(token: u32) -> Option<Coin> {
        CoinTable::read().get_index_pk().get(&token)
    }
    /// The coin whose contract is `contract` (all zeros: ETH), or none.
    #[action]
    fn coinOf(contract: EthAddress) -> Option<Coin> {
        coin_of(&contract)
    }
    /// What the bridge holds for `account` of the coin `token`
    /// (`<token>.<account>.16`): what a withdrawal is taken from. For the
    /// bridge's own query service, which tells it to that account only: an
    /// escrow is read by its trustee, its beneficiary and the token's
    /// owner, and nobody else.
    #[action]
    fn heldFor(token: u32, account: AccountNumber) -> u64 {
        assert_eq!(
            Some(get_sender()),
            AccountNumber::from_exact("eth+1").ok(),
            "For the bridge's query service"
        );
        Tokens::call()
            .getEscrow(coin(token).token, held_for(account))
            .amount
            .value
    }
}
#[cfg(all(test, target_family = "wasm"))]
mod tests;
