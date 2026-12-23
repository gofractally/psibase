//! THE BRIDGE'S ROWS. Each is one of two things, and each table says which:
//!
//! - HISTORY: a credited deposit (`DepositTable`), a FINISHED request (paid
//!   or cancelled, `RequestTable`), a SETTLED batch (`BatchTable`) with its
//!   revisions, signatures and signing links. Kept `HISTORY_SECONDS` (548
//!   days) from the time on the row, then removed by the clean-up (`lib.rs`,
//!   "HISTORY AND ITS CLEAN-UP"): nothing the bridge decides reads one.
//! - WHAT THE BRIDGE DECIDES BY, NEVER REMOVED: an open request, an
//!   outstanding batch, and every other table: the outputs (`UtxoTable`: the
//!   guard against a second credit), the bridge's transactions (`TxTable`:
//!   the guard that one is no deposit), addresses, scripts, keys, the
//!   config, the fees, the window.
use btcbridge_core as btc;
use psibase::AccountNumber;
#[psibase::service_tables]
pub mod tables {
    use super::*;
    /// The bridge's state. NEVER REMOVED.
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
        pub policy: String,
        pub token: u32,
        pub treasury: AccountNumber,
        pub next_address: u32,
        pub next_request: u64,
        pub next_batch: u32,
        pub reserve: u64,
        pub liability: u64,
        pub escrow: u64,
        /// What the bridge holds towards spending the coins it has not spent: the sum of their
        /// `Utxo::prepaid`. It is in the bridge's own balance, beside the escrow.
        pub prepaid: u64,
        pub paused: bool,
        pub reason: String,
    }
    impl Config {
        #[primary_key]
        fn pk(&self) {}
    }
    /// A deposit address and whose it is, for good. NEVER REMOVED.
    #[table(name = "AddressTable", index = 1)]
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
    pub struct DepositAddress {
        #[primary_key]
        pub index: u32,
        pub owner: AccountNumber,
        pub address: String,
        pub script: String,
    }
    impl DepositAddress {
        #[secondary_key(1)]
        fn by_owner(&self) -> (AccountNumber, u32) {
            (self.owner, self.index)
        }
    }
    /// A script of the bridge's own (a deposit address's, a batch's change): what says a paid
    /// output is the bridge's, and whose. NEVER REMOVED.
    #[table(name = "ScriptTable", index = 2)]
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
    pub struct CustodyScript {
        #[primary_key]
        pub script: String,
        pub branch: u32,
        pub index: u32,
        pub owner: AccountNumber,
    }
    /// A Bitcoin output the bridge was paid: a credited deposit, or a batch's change. NEVER
    /// REMOVED, spent or not: it is THE GUARD against a second credit of one output (`deposit`:
    /// "Bitcoin output already processed") and the record of what the bridge holds. The deposit's
    /// receipt (`DepositTable`) is history and goes; this row does not.
    #[table(name = "UtxoTable", index = 3)]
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
    pub struct Utxo {
        #[primary_key]
        pub id: String,
        pub txid: String,
        pub vout: u32,
        pub value: u64,
        pub branch: u32,
        pub index: u32,
        pub height: u32,
        pub block: String,
        pub status: u8,
        pub batch: u32,
        /// What was paid towards the fee of spending this coin when it became the bridge's: by
        /// its depositor out of the deposit, or by the batch whose change it is. The batch that
        /// spends it is charged that much less.
        pub prepaid: u64,
    }
    impl Utxo {
        #[secondary_key(1)]
        fn by_status(&self) -> (u8, u32, String) {
            (self.status, self.height, self.id.clone())
        }
        /// By value among the coins of one status: a batch is paid from the largest available
        /// coins and takes the smallest along (`btc::build_plan`).
        #[secondary_key(2)]
        fn by_value(&self) -> (u8, u64, String) {
            (self.status, self.value, self.id.clone())
        }
        pub fn input(&self) -> btc::Input {
            btc::Input {
                txid: self.txid.clone(),
                vout: self.vout,
                value: self.value,
                branch: self.branch,
                index: self.index,
                height: self.height,
                prepaid: self.prepaid,
            }
        }
    }
    /// A withdrawal request. OPEN (`status` 0 queued, 1 in a batch, 4 fee allowance too low, 5
    /// waiting for the reserve; `finished` 0) it is what the bridge owes and is NEVER REMOVED.
    /// FINISHED (2 paid, 3 cancelled) it STAYS A ROW and is HISTORY: kept `HISTORY_SECONDS` from
    /// `finished`, then removed by the clean-up. Its funds were settled in the action that
    /// finished it, and its id is never issued again (`Config.next_request`).
    #[table(name = "RequestTable", index = 4)]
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
    pub struct Withdrawal {
        #[primary_key]
        pub id: u64,
        pub owner: AccountNumber,
        pub address: String,
        pub script: String,
        pub amount: u64,
        pub max_fee: u64,
        pub service_fee: u64,
        pub created: u64,
        pub status: u8,
        pub batch: u32,
        pub paid_fee: u64,
        pub txid: String,
        /// When it finished: the time (seconds since 1970) of the block that proved its payment
        /// (`complete`) or cancelled it (`cancel`). 0: open.
        pub finished: u64,
        /// The state it was cancelled from (0 queued, 4 fee allowance too low, 5 waiting for the
        /// reserve). None unless `status` is 3 (cancelled).
        pub cancelled_from: Option<u8>,
    }
    impl Withdrawal {
        #[secondary_key(1)]
        fn by_status(&self) -> (u8, u64) {
            (self.status, self.id)
        }
        #[secondary_key(2)]
        fn by_owner(&self) -> (AccountNumber, u64) {
            (self.owner, self.id)
        }
        /// THE CLEAN-UP'S ORDER: finished requests by when they finished, oldest first. An open
        /// request is at 0, below every time the clean-up asks from (1).
        #[secondary_key(3)]
        fn by_finished(&self) -> (u64, u64) {
            (self.finished, self.id)
        }
        /// AN ACCOUNT'S REQUESTS, THE OPEN ONES BEFORE THE FINISHED ONES: the owner, then
        /// `finished` (THE OPEN STATE: 0 while the request is open, and from then on the time
        /// it finished), then the request's number.
        /// OPEN is status 0, 1, 4 or 5 (queued, in a batch, fee allowance too low, waiting for
        /// the reserve); FINISHED is 2 or 3 (paid, cancelled).
        /// An account's open requests are the range `(owner, 0, ..)`, and read from its end
        /// they are newest first: what the bridge owes an account is read by this key (the
        /// query service's `mine`) and is never behind what the account finished. Its finished
        /// ones follow, by when they finished; read from the end, the one finished last first.
        /// (A key is made of members only, so the order "newest first" is the reader's, from
        /// the end, and not a member counted down.) WHAT KEEPS THE KEY RIGHT: `finished` is
        /// written where the status becomes paid or cancelled and nowhere else (`complete`,
        /// `cancel`), so the entry moves from the open ones to the finished ones exactly then;
        /// `withdraw` and `makeBatch` write the open statuses, and leave it at 0.
        #[secondary_key(4)]
        fn by_owner_open(&self) -> (AccountNumber, u64, u64) {
            (self.owner, self.finished, self.id)
        }
        pub fn payment(&self) -> btc::Payment {
            btc::Payment {
                id: self.id,
                script: self.script.clone(),
                amount: self.amount,
                max_fee: self.max_fee,
            }
        }
    }
    /// A batch of withdrawals: one Bitcoin transaction the bridge fixed. OUTSTANDING (`status` 0,
    /// `settled` 0) it is NEVER REMOVED. SETTLED (`status` 1: its payment was proven) it is
    /// HISTORY, with its revisions, signatures and signing links: kept `HISTORY_SECONDS` from
    /// `settled`, then removed by the clean-up, those rows first and this one last.
    #[table(name = "BatchTable", index = 5)]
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
        pub id: u32,
        pub status: u8,
        pub created: u64,
        pub current_revision: u32,
        pub requests: Vec<u64>,
        pub txid: String,
        /// When it was settled: the time (seconds since 1970) of the block that proved its
        /// payment (`complete`). 0: outstanding.
        pub settled: u64,
    }
    impl Batch {
        #[secondary_key(1)]
        fn by_status(&self) -> (u8, u32) {
            (self.status, self.id)
        }
        /// THE CLEAN-UP'S ORDER: settled batches by when they were settled, oldest first. An
        /// outstanding batch is at 0, below every time the clean-up asks from (1).
        #[secondary_key(2)]
        fn by_settled(&self) -> (u64, u32) {
            (self.settled, self.id)
        }
    }
    /// A batch's transaction as planned: revision 0, and one more for each raised fee. Its
    /// batch's row: history once the batch is settled, and removed with it.
    #[table(name = "RevisionTable", index = 6)]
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
    pub struct Revision {
        pub batch: u32,
        pub revision: u32,
        pub plan: String,
        pub policy: String,
        pub authorized_block: u32,
        pub created: u64,
        pub raw: String,
    }
    impl Revision {
        #[primary_key]
        fn pk(&self) -> (u32, u32) {
            (self.batch, self.revision)
        }
    }
    /// One signer's signatures of a batch's revision. Its batch's row: removed with it.
    #[table(name = "SignatureTable", index = 7)]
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
    pub struct SignerResponse {
        pub batch: u32,
        pub revision: u32,
        pub signer: u8,
        pub signatures: Vec<String>,
    }
    impl SignerResponse {
        #[primary_key]
        fn pk(&self) -> (u32, u32, u8) {
            (self.batch, self.revision, self.signer)
        }
    }
    /// A Bitcoin transaction the bridge itself fixed (each revision of each batch), by its id.
    /// NEVER REMOVED: it is THE GUARD that a bridge transaction is no deposit (`deposit`: "Bridge
    /// transaction is not a new deposit"; `reportSpend`), and it outlives its batch's rows.
    #[table(name = "TxTable", index = 8)]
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
    pub struct TxRecord {
        #[primary_key]
        pub txid: String,
        pub batch: u32,
        pub revision: u32,
    }
    /// The signing app's request for one signer's signature of one input of a batch's revision.
    /// Its batch's row: removed with it.
    #[table(name = "SigningLinkTable", index = 9)]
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
    pub struct SigningLink {
        pub batch: u32,
        pub revision: u32,
        pub signer: u8,
        pub input: u32,
        pub request: u64,
    }
    impl SigningLink {
        #[primary_key]
        fn pk(&self) -> (u32, u32, u8, u32) {
            (self.batch, self.revision, self.signer, self.input)
        }
    }
    /// One of the three custody keys, at the signing app. NEVER REMOVED.
    #[table(name = "CustodyKeyTable", index = 10)]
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
    pub struct CustodyKey {
        #[primary_key]
        pub signer: u8,
        pub key: u32,
        pub provider: AccountNumber,
    }
    #[derive(
        Clone,
        Debug,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct FeeTerms {
        pub fee_bps: u16,
        pub publisher_bps: u16,
    }
    /// The deposit fee that applies, and the one announced. NEVER REMOVED.
    #[table(name = "DepositFeesTable", index = 11)]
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
    pub struct DepositFees {
        pub current: FeeTerms,
        pub pending: Option<FeeTerms>,
        pub activates_at: u64,
    }
    impl DepositFees {
        #[primary_key]
        fn pk(&self) {}
    }
    /// A CREDITED DEPOSIT'S RECEIPT: what was proven, for whom, and how it was split, written by
    /// `deposit`. HISTORY: kept `HISTORY_SECONDS` from `credited_at`, then removed by the
    /// clean-up. Nothing the bridge decides reads it: what refuses a second credit of the output
    /// is its `UtxoTable` row, which stays.
    #[table(name = "DepositTable", index = 12)]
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
        pub id: String,
        pub txid: String,
        pub vout: u32,
        pub owner: AccountNumber,
        pub address_index: u32,
        pub value: u64,
        pub credited: u64,
        pub fee: u64,
        /// What the deposit paid towards spending its own coin (`Utxo::prepaid`). With `credited`
        /// and `fee` it is the whole `value`.
        pub spend_cost: u64,
        pub bounty: u64,
        pub publisher: Option<AccountNumber>,
        pub fee_bps: u16,
        pub publisher_bps: u16,
        pub height: u32,
        pub block: String,
        pub credited_at: u64,
    }
    impl Deposit {
        #[secondary_key(1)]
        fn by_height(&self) -> (u32, String) {
            (self.height, self.id.clone())
        }
        #[secondary_key(2)]
        fn by_owner(&self) -> (AccountNumber, u32, String) {
            (self.owner, self.height, self.id.clone())
        }
        /// THE CLEAN-UP'S ORDER: by when it was credited, oldest first.
        #[secondary_key(3)]
        fn by_credited(&self) -> (u64, String) {
            (self.credited_at, self.id.clone())
        }
    }
    /// The reporting window's closed frontier (see the core library): every Bitcoin block at or
    /// below it can no longer have a deposit reported. It only rises. NEVER REMOVED.
    #[table(name = "WindowTable", index = 13)]
    #[derive(
        Clone,
        Debug,
        Default,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Window {
        pub frontier: u32,
    }
    impl Window {
        #[primary_key]
        fn pk(&self) {}
    }
}
