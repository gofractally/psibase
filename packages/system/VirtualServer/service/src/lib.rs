#![allow(non_snake_case)]

pub mod adjuster;
pub mod resource_type;
pub mod roll;
pub mod rpc;
pub mod tables;
pub use crate::tables::DEFAULT_AUTO_FILL_THRESHOLD_PERCENT;

mod billing;
mod db;
mod events;
mod figures;
mod fuel;
mod math_utils;
mod tx_cache;

/// # Virtual Server Service
///
/// This service defines a "virtual server" that represents the subset of a real server that
/// a node operator dedicates to running their network node. A user then interacts with one
/// or more virtual servers that are peered together to form a network. The network has
/// effective specifications that are derived from (and necessarily lower than) the virtual
/// server specs. The difference in specs comes from various overhead costs incurred by the
/// management of the network.
///
/// Example diagram:
///
/// .------------------------.  .------------------------.  .------------------------.
/// |     Actual Server 1    |  |     Actual Server 2    |  |     Actual Server 3    |
/// |                        |  |                        |  |                        |
/// |    100 Gbps network    |  |    50 Gbps network     |  |    100 Gbps network    |
/// |       2 TB disk        |  |       1 TB disk        |  |      300 GB disk       |
/// |                        |  |                        |  |                        |
/// | .--------------------. |  | .--------------------. |  | .--------------------. |
/// | |  Virtual Server 1  | |  | |  Virtual Server 2  | |  | |  Virtual Server 3  | |
/// | |  10 Gbps network   | |  | |  10 Gbps network   | |  | |  10 Gbps network   | |
/// | |    100 GB disk     | |  | |    100 GB disk     | |  | |    100 GB disk     | |
/// | '---------+----------' |  | '---------+----------' |  | '---------+----------' |
/// '-----------|------------'  '-----------|------------'  '-----------|------------'
///             |                           |                           |
///             |                           V                           |
///             |        .--------------------------------------.       |
///             |        |               Network                |       |
///             +------->|  .--------------------------------.  |<------+
///                      |  |            1 Gbps              |  |
///                      |  |    50 GB replicated storage    |  |
///                      |  |    50 GB node-local storage    |  |
///                      |  '-------------------------------'   |
///                      '-------------------^------------------'
///                                          |
///                                          v
///                                    .-----------.
///                                    |   User    |
///                                    '-----------'
///
/// This service also manages monitoring all of the network's resource consumption, and exposes
/// an interface that can be used to tune a billing system for rate-limiting per-account resource
/// consumption. Users can send billing tokens into a "reserve" that can be subsequently redeemed for
/// resource consumption.
///
/// ## Prepaid credit (gofractally/psibase#2408)
///
/// What an account has to spend on resources ("fuel") is in two places. Its CREDIT is a figure
/// in this service's own table: a transaction lowers it by what it cost, in one write of that
/// row, and the token service is not entered. Its FUEL ESCROW (`vserver.<account>.fuel` in the
/// `tokens` service) is where what is bought for it arrives and waits. The escrow is taken
/// WHOLE into the credit, in one transfer into this service's own balance, when the credit is
/// under the floor (`set_billing_params`) before a transaction runs, when a transaction costs
/// more than the credit, or when the account asks (`refresh_res`); never otherwise. A
/// transaction that the credit and the escrow together cannot pay for is refused.
///
/// What a transaction cost is told to its payer by a UI event
/// (`psibase::services::virtual_server::Billed`), which is not stored; an account may have a
/// history event kept as well, or no event at all (`set_billing_events`).
///
/// As physical resources (CPU, disk space, network bandwidth, etc.) are consumed, the
/// real-time price of the resource is billed to the user's reserved balance. Reserved system
/// tokens do not equate to any specific resource amounts, since it's dependent upon the spot
/// price of the consumed resource at the time of consumption.
///
/// ## How a transaction is billed (gofractally/psibase#2437)
///
/// `Transact` calls this service TWICE in every transaction, and nowhere else (the
/// billing interface, `psibase::services::billing`):
///
/// 1. `startTransaction`, before the first action's authority is checked: who pays, the
///    transaction's size, the gas it states for the checks of its claims. The payer's
///    credit is read, and THE ANSWER IS ITS CPU LIMIT.
/// 2. (The transaction's actions run. THIS SERVICE IS NOT CALLED WHEN A SERVICE WRITES.)
/// 3. `endTransaction`: THE SETTLEMENT. The size is charged; the time the transaction
///    ran, and with it the time its stated gas stands for (`cpu_proof_rate`); and what
///    the transaction stored. Nothing is called after it: what settlement itself stores
///    is told with the next settlement (below).
///
/// While the actions run this service may set another CPU limit, with the one call back
/// of the interface (`transact::setTransactionLimits`): when the payer's fuel is
/// refilled, or a reserve is named to pay.
///
/// **Storage is settled root action by root action** (gofractally/psibase#2445).
/// The node keeps counters of the bytes an execution's writes add to and remove
/// from objective state (doc/consensus/storage-billing.md). `Transact` reads them
/// before anything of the transaction has run and when each of its root actions
/// has returned, leaves out the spans in which the system worked on its own
/// account (the record of the transaction, and 1 above), and passes one figure
/// per root action in `endTransaction`. What this service stored itself inside
/// an action (a row of fuel when an escrow is taken there) it measures and takes
/// off that action's figure (`tx_cache/started.rs`).
/// For each, in order, with `a` bytes added, `r` removed and `P` the payer's
/// bytes paid for:
///
/// * `c = min(r, P)` of the removed bytes are the payer's own; the other `r - c`
///   go to THE POOL OF FREED BYTES, which is divided among all accounts in
///   proportion to their bytes paid for; an account's share becomes its
///   reserved disk at the start of its next transaction;
/// * `a - c > 0` is a USE of disk: from the payer's reserved disk first, at no
///   cost, then from the market, at the curve's price and the surge fee
///   (`get_disk_cost`, query `diskQuote`);
/// * `a - c < 0` is a FREE: the bytes join the payer's reserved disk, at the
///   payer's own average cost of its bytes in use. No tokens are paid;
/// * `a - c = 0`: nothing.
/// * `writeOnlyAdded` (events and the like) is recorded in the payer's billing
///   event and not charged: the write-only database has no price yet.
///
/// A row is not billed its key and value but what the node counts it as, one curve over
/// `n = key + value` (gofractally/psibase#2509): `n + 12 + n*n/256` up to 178 bytes and
/// `n + 136` above, so a row of 16 bytes is 29, one of 64 is 92 and one of 1000 is 1136. A
/// row written again is the difference of the two figures. The curve is fixed in the node's
/// code: `psibase::storage_cost` is the rule, for this service and for a client, and
/// `get_storage_cost` and the query `storageCost` say its three numbers, to show and not
/// to compute with.
///
/// **What nobody pays for takes capacity all the same**: what the system stored
/// in the transaction (`systemStored`: the payer's credit row when its escrow is
/// first taken, the record of the transaction, and what was stored since the last
/// end that no billing service was told of: blocks' starts, the block's event
/// merkle tree, and what the settlement before stored itself, a credit or disk
/// account row it made), and everything a transaction without a payer stored
/// (the boot's; any transaction while billing is off). Such bytes move the bytes
/// left and not the collateral, and are counted (`unpaid`). WHAT A SETTLEMENT
/// ITSELF STORES IS COUNTED ONE TRANSACTION LATER, with the next settlement: until
/// then the bytes left do not have it.
///
/// A transaction that fails is not settled: no charge, no row, the curve where it was.
///
/// The payer is told the storage figures with the rest (`Billed`: bytes added, removed, the
/// net, the one charge or refund, the write-only bytes), in the UI event and, where the
/// account keeps one, the history event (`billedHistory`).
///
/// Note that this service is unopinionated about how the user gets the billing tokens with
/// which to pay for the resources. This allows for networks wherein users' billing token
/// balances are distributed manually by a custodian, as well as networks wherein the
/// token is distributed by other means (e.g. proof of work, proof of stake, etc.).
///
/// To use:
/// 1 - The account `transact` names this service as the one that bills
///     (`transact::setBillingService`). Transact then makes the first call,
///     `startBilling`: it counts what the chain stores and derives the network specs
///     using the default server specs.
/// 2 - Call `init_billing`: Initializes the billing system, naming the token (of the
///     `tokens` service) that resources are billed in. The specified `fee_receiver`
///     will receive all of the fees paid in it for resources by users.
/// 3 - Call `enable_billing`: When ready, calling this action enables the
///     billing system. The caller must have already filled their resource buffer because
///     this action is itself billed.
///
/// > Note: typically, step 1 should be called at system boot, and therefore the network should
/// >       always at least have some server specs and derived network specs.
///
/// After each of the above steps, the billing service will be enabled, and users will be
/// required to buy resources to transact with the network. Use the other actions in this
/// service to manage server specs, network variables, and billing parameters, as needed.
///
/// ## Disk: reservations, the surge fee and the index (gofractally/psibase#2445)
///
/// See `tables/capacity_limit_pricing.rs` (the curve: collateral and bytes left
/// are its own state) and `tables/disk.rs` (the movements, the surge fee, the
/// index). `INTERFACE.md` beside this crate lists what is offered.
///
/// THE NODE'S OWN ROWS: rows the node writes on its own in the objective
/// native database, by their native table.
///
/// The rule: "consumed" (the prealloc measured at the start, then what `Transact`
/// says each transaction stored) covers the rows that transactions write and
/// the node reports. A row the node writes by itself, outside every
/// transaction's count, is outside it: it is left out of the prealloc here and
/// of every scan that is compared with "consumed" (the tests' invariant), by
/// this one list. Under the curve every byte of a row counts
/// (gofractally/psibase#2509), so a row of the node's that is left in would
/// move the scan by what the node changes it by, billed to nobody.
///
/// Each member is a table the node writes with its own `kvPut` and not through
/// a service's counted write (libraries/psibase/native and rust/node, both):
///
/// - `STATUS_TABLE` (1): rewritten at the start and at the end of every block
///   (BlockContext.cpp `start`, `callStartBlock`'s caller and `writeRevision`;
///   block_context.rs the same three).
/// - `DELTA_COMMIT_TABLE` (25): a commit to a delta set that a block carries
///   is put when the block is applied and removed by the block that reveals
///   the set (deltaAttest.cpp `DatabaseRows::put`/`remove`; delta_attest.rs
///   `impl Rows for Database`).
/// - `DELTA_ATTEST_TABLE` (26): the one row of what is revealed and attested
///   and of the blocks within a change of the producers, rewritten by
///   `noteBlock` at the start of a block (the same two places).
/// - `RECENT_BLOCK_TABLE` (30): the record of recent blocks, put where the
///   status row is written at the end of a block (BlockContext.cpp
///   `writeRevision`; block_context.rs `write_revision`), the new head's id in
///   each slot its number writes. No service can put or remove there. A slot's
///   row is new the first time it is written and is the same size ever after:
///   128 slots for the low 7 bits of a block's number, and 128 for the chain's
///   first block and the multiples of 8,192. So at most 256 rows for a chain's
///   life, 54 each as a row is counted (a key of 4 bytes, a value of 33):
///   13,824. (The bound is the key's and the row's form: a slot is one byte
///   and the row is 33 bytes. A state delta's put is held to both and its
///   removal is refused, doc/consensus/claims-build.md 2.2.)
/// - `DEPLOYMENT_TABLE` (33): the deployment tree, whose rows the node puts
///   and removes at the end of a block
///   (rust/node/psinode-native/src/deployments.rs `finish`; the node program
///   written in C++ does not have it yet). No service can put or remove
///   there. A LEAF EXISTS ONLY WHILE A ROW OF ITS ACCOUNT DOES: an account
///   has a leaf exactly while it has a code row with a hash (table 2) or a
///   row of code entries (table 34). (A number whose primary is 0 is no
///   account and has no leaf whatever rows it has; the node refuses both
///   rows of one where a block or a state delta writes them, and a
///   snapshot's rows are held only by the signed hash of the whole state.)
///   A service's action writes both rows through the counted write; the
///   code rows of the first block's own services are written by the node
///   and are in the prealloc, as every row of genesis is. For each account
///   that has a leaf the tree holds at most two rows, each of a fixed largest
///   size: the leaf's row (a key of 12 bytes; a value of 66 bytes and 33
///   more for each entry of a kind above 1, so at most 66 + 254 * 33 =
///   8,448) and a fork (a key of 12 bytes, a value of 82): N leaves have
///   N - 1 forks. And the chain has one root row (a key of 3 bytes, a value
///   of 41). So what the tree holds is bounded by the rows that give it its
///   leaves, which are counted rows and the first block's, and a leaf goes
///   at the end of the block in which the last of its account's two rows
///   goes. The code rows and the rows of code entries themselves stay in
///   "consumed".
///
/// Every other table of the native database stays in: the code rows (2, 3),
/// the configuration rows (5, 6, 7), the notify rows (8), the scheduled
/// snapshot rows (12) and the index configuration (24) are written by a
/// service's action through the counted write (after genesis, whose rows are
/// in the prealloc), and the node counts them like any other row. (But for a
/// row of stored code, table 3: it is counted 4 times what its code inflates
/// to where that is more than its length, and never as removed
/// (doc/consensus/storage-billing.md). The prealloc counts the code a chain
/// starts with by its length: what a chain starts with is nobody's bill. So
/// "consumed" stands above what is stored by that difference for each code
/// stored afterwards, and by the whole count of one that has gone again.)
///
/// One exception is known and is not put right here (gofractally/psibase#2437):
/// the producers' service writes the status row too, with the pending
/// producers, through the counted write, so what the row grows by in that
/// write is in "consumed" though the row is one of these.
pub const NODE_OWN_NATIVE_TABLES: [psibase::NativeTable; 5] = [
    psibase::STATUS_TABLE,
    psibase::DELTA_COMMIT_TABLE,
    psibase::DELTA_ATTEST_TABLE,
    psibase::RECENT_BLOCK_TABLE,
    psibase::DEPLOYMENT_TABLE,
];

/// The native table of a key of the native database (its first two bytes,
/// big-endian as keys are), if it has one.
pub fn native_table_of(key: &[u8]) -> Option<psibase::NativeTable> {
    (key.len() >= 2).then(|| u16::from_be_bytes([key[0], key[1]]))
}

/// Whether a row of the native database is one of the node's own
/// ([`NODE_OWN_NATIVE_TABLES`]).
pub fn is_node_own_row(key: &[u8]) -> bool {
    native_table_of(key).is_some_and(|table| NODE_OWN_NATIVE_TABLES.contains(&table))
}

#[psibase::service(
    name = "vserver",
    recursive = "true",
    tables = "tables::tables",
    query = "crate::rpc::Query"
)]
mod service {
    use crate::billing;
    use crate::fuel;
    use crate::tables::disk::{self, Disk as DiskRows};
    use crate::tables::tables::{UserSettings, *};
    use crate::tx_cache;
    use crate::tx_cache::accrual;
    use crate::tx_cache::balance_cache;
    use psibase::services::billing::{
        BillingInit, QueueQuestion, TransactionLimits, TransactionStart, TransactionUsage,
    };
    use psibase::services::events;
    use psibase::services::{
        accounts::Wrapper as Accounts,
        token_types::Quantity,
        tokens::Wrapper as Tokens,
        transact::Wrapper as Transact,
        virtual_server::{
            Candle, DiskAccount, DiskIndex, DiskParams, DiskRecord, Fuel, StorageCost,
            BILLING_HISTORY, BILLING_QUIET,
        },
    };
    use psibase::{abort_message, *};
    use std::cmp::min;

    use crate::resource_type::ResourceType;
    use ResourceType::{Cpu, Disk, Net};

    /// What the rows of a database are billed as, in all: the sum of
    /// `storage_cost(key, value)`, which is what the node counts a row as
    /// when it is written, over the rows `counted` takes.
    fn db_used_bytes(db: DbId, counted: impl Fn(&[u8]) -> bool) -> u64 {
        let handle = KvHandle::open_direct(db, &[], KvMode::Read);
        let mut total: u64 = 0;
        let mut from: Vec<u8> = Vec::new();
        while let Some((key, value_size)) = kv_first_size(&handle, &from, &[]) {
            if counted(&key) {
                total = crate::math_utils::add_or_fail(
                    total,
                    storage_cost(key.len() as u64, value_size as u64),
                    "disk accounting",
                );
            }
            from = key;
            from.push(0); // the next search starts past this row
        }
        total
    }

    /// What is stored already when billing starts: every row of the two
    /// objective databases but the node's own rows, which are outside
    /// "consumed" (`NODE_OWN_NATIVE_TABLES` has the rule).
    ///
    /// So that list is part of what the service records, not only of what
    /// the tests scan: `startBilling` keeps this figure as the chain's
    /// prealloc and puts it on the curve as bytes nobody paid for. A table
    /// that joins the list lowers both, on a chain whose start runs
    /// afterwards, by what its rows that are there at the start are counted
    /// as (54 for each row of table 30): the node's own rows are in neither
    /// the prealloc nor what is counted after it.
    fn get_prealloc() -> u64 {
        let native = db_used_bytes(DbId::Native, |key| !crate::is_node_own_row(key));
        let service = db_used_bytes(DbId::Service, |_| true);
        crate::math_utils::add_or_fail(native, service, "disk accounting")
    }

    /// What a single fixed-width table row is billed as. (Fixed width
    /// matters: the sample stands for the row that is written, and under
    /// the curve a row of another length is another figure.)
    fn row_size<R: TableRecord, T: Table<R>>(table: &T, sample: &R) -> u64 {
        let prefix = psio::to_key(&(T::SERVICE, T::TABLE_INDEX));
        let key = table.serialize_key(0, &sample.get_primary_key());
        storage_cost(
            (prefix.len() + key.data.len()) as u64,
            psio::to_pssz(&sample).len() as u64,
        )
    }

    /// The settings that need no exact point, made once: the first prices
    /// of bandwidth and CPU, and the index of the billing events.
    fn first_settings() {
        if RateLimitPricing::get(Net).is_some() {
            return;
        }

        // Initialize network resource consumption tracking
        // (The last figure is the rate stated proof gas is billed at, which
        // only the CPU row has a use for.)
        RateLimitPricing::initialize(Net, 5, 600, 1800, 8, 0);
        RateLimitPricing::initialize(
            Cpu,
            5,
            600,
            1800,
            1_000_000,
            psibase::claim_gas::DEFAULT_PICOSECONDS_A_UNIT,
        );

        // Event indexes
        events::Wrapper::call().addIndex(EventDb::HistoryEvent, SERVICE, method!("billed"), 0);
    }

    /// The settings that need no exact point (`first_settings`). Anybody
    /// may send it, at any time; it is done once.
    ///
    /// IT MAKES NO CALL OF `Transact` AND DOES NOT START THE SERVICE
    /// (gofractally/psibase#3467): `startBilling` does, which `Transact`
    /// calls when the account `transact` names this service, and which
    /// makes these settings too where they are not made. So this package's
    /// postinstall does not send `init`, and where somebody sends it
    /// before the service is named, nothing is lost: the count is taken in
    /// the start action, which finds these rows there.
    #[action]
    fn init() {
        first_settings();
    }

    /// THE START ACTION of the billing interface
    /// (`psibase::services::billing`): the first call `Transact` makes of
    /// the service it is told bills, from inside
    /// `transact::setBillingService`, after it has written the row that
    /// names this service. `facts` is the block it is started in.
    ///
    /// THE COUNT IS TAKEN HERE. `Transact` reads what the execution has
    /// stored when this action has returned and tells this service of what
    /// is stored after that reading only. So everything stored when this
    /// action returns has to be in the count: written before the db scan,
    /// or added by hand after it. Nothing of what this action stores is
    /// told to it.
    ///
    /// Refused from any sender but `Transact`; refused where `Transact`
    /// does not name this service as the one that bills, so nobody sends
    /// it by hand; refused a second time, because the count is taken once
    /// (a service that was set to none and is named again would have
    /// missed what was stored in between).
    #[action]
    fn startBilling(facts: BillingInit) {
        assert_eq!(
            get_sender(),
            Transact::SERVICE,
            "[startBilling] Unauthorized"
        );
        if Transact::call().getBillingService() != SERVICE {
            abort_message(
                "[startBilling] transact has not named this service as the one that bills",
            );
        }
        if InitRow::is_init() {
            abort_message("[startBilling] billing was started before");
        }

        // Written before the scan, which counts them (where `init` has
        // not written them already).
        first_settings();

        // `InitRow`, `NetworkSpecs`, `CapacityPricing` and the index's first
        // point (`DiskSurge::initialize`) are necessarily written after the
        // db scan. Therefore we must explicitly add what they are billed as
        // into the prealloc. Everything is counted as the node counts a row:
        // its cost, not its key and value (gofractally/psibase#2509).
        // (A checked sum, as `get_prealloc`'s own is, failing in the same
        // words, `disk accounting overflow`: the count of what a chain
        // stores has no bound of its own that this code could state.)
        let stored = get_prealloc();
        let prealloc = [
            row_size(&crate::db::write::<InitTable, _>(), &InitRow::default()),
            row_size(
                &crate::db::write::<NetworkSpecsTable, _>(),
                &NetworkSpecs::default(),
            ),
            row_size(
                &crate::db::write::<CapacityPricingTable, _>(),
                &CapacityPricing::default(),
            ),
            row_size(
                &crate::db::write::<IndexPointsTable, _>(),
                &IndexPoints {
                    points: vec![IndexPoint::default()],
                },
            ),
        ]
        .into_iter()
        .fold(stored, |sum, row| {
            crate::math_utils::add_or_fail(sum, row, "disk accounting")
        });

        InitRow::init(prealloc);

        // Must run after `InitRow::init` because it transitively depends on `InitRow::used_bytes()`
        NetworkSpecs::update();
        let billable_obj_storage = NetworkSpecs::get_assert().obj_storage_bytes;

        // Disk capacity pricing parameters:
        //   `DISK_CURVE_D` controls the aggressiveness of the constant-product curve.
        //   Smaller values make pricing flatter near the endpoints; larger values
        //   make pricing steeper.
        const DISK_CURVE_D: u64 = 15;
        // The parameters of reservations, the surge fee and the index
        // start at their defaults and are settings from here on
        // (`set_disk_params`).
        let disk_params = DiskParams::default();
        CapacityPricing::initialize(
            Disk,
            billable_obj_storage,
            DISK_CURVE_D,
            disk_params.give_back_fee_ppm,
        );

        // What is there already: bytes nobody paid for. (The row is there
        // and keeps its size, here and when the surge figures are put in
        // it: these writes add nothing to the count.)
        let mut pricing = CapacityPricing::get_assert(Disk);
        pricing.account(prealloc as i128);
        pricing.put();
        // (the surge figures in that row, and the index's first point:
        // the row added by hand above)
        DiskSurge::initialize(&disk_params, facts.blockNum);
    }

    #[pre_action(exclude(init, startBilling))]
    fn check_init() {
        InitRow::check_init();
    }

    /// Initializes the billing system
    ///
    /// Resources are billed in `token`, a token of the `tokens` service: there is
    /// no token of the network's, so the one this service takes is named here.
    /// This publishes the service's offers for it: fuel (`vserver.<account>.fuel`)
    /// and named reserves of fuel, which anybody may then open and pay into for
    /// anybody, the escrow fees are paid into, and the escrow an inviter's
    /// commission is paid into where its balance would not take it.
    ///
    /// The fees collected for `fee_receiver` are counted as owed to it, and paid
    /// by `pay_fees` into an escrow this service holds for it
    /// (`psibase::services::virtual_server::fees_address`), from which it
    /// withdraws to its own balance when it likes, with a `tokens` transfer of
    /// its own, of any part. A deposit into an escrow by its trustee lands
    /// whatever the beneficiary's state for the token is, so nothing is asked of
    /// the receiver.
    ///
    /// After calling this action, the billing system is NOT yet enabled. The
    /// `enable_billing` action must be called explicitly to enable user billing.
    #[action]
    fn init_billing(fee_receiver: AccountNumber, token: u32) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        assert!(Accounts::call().exists(fee_receiver), "Fee_receiver DNE");
        let billing_token = Tokens::call()
            .getToken(token)
            .expect("Billing token not found");
        // THE BILLING TOKEN'S ISSUER MUST BE UNABLE TO STOP A SETTLEMENT,
        // for good. Four things, each irreversible in the token service,
        // so each holds from here on:
        // - the token is never proxied (`may_proxy` 0): no transfer of it
        //   is routed to its issuer's service, which could refuse it;
        // - unrecallable: the issuer takes from no address;
        // - unfreezable: the issuer freezes no address (with this
        //   service's balance frozen every settlement fails, the
        //   transaction that would unfreeze it among them);
        // - uncancellable: the issuer cannot cancel the issuance, after
        //   which nothing of the token moves.
        use psibase::services::tokens::TokenSettings;
        assert!(
            billing_token.may_proxy.is_empty(),
            "the billing token must not be proxied (may_proxy 0)"
        );
        assert!(
            billing_token.flags.has(TokenSettings::UNRECALLABLE),
            "the billing token must be unrecallable"
        );
        assert!(
            billing_token.flags.has(TokenSettings::UNFREEZABLE),
            "the billing token must be unfreezable"
        );
        assert!(
            billing_token.flags.has(TokenSettings::UNCANCELLABLE),
            "the billing token must be uncancellable"
        );
        let max_supply = billing_token.max_issued;

        BillingConfig::initialize(fee_receiver, token);

        // THIS SERVICE ACCEPTS THE BILLING TOKEN: its own act (`accept`,
        // with its event), which is what lets it hold the token as a
        // trustee at all, the fuel escrows it offers below among them. It
        // opens this service's balance row, which stays from then on: a
        // payer's escrow is taken into that balance, at points where
        // nothing may be allocated, so the row has to be there before the
        // first is taken. Deposits by others land.
        Tokens::call().accept(token);
        Tokens::call().setState(token, psibase::services::tokens::STATE_ACCEPT);
        for (kind, terms) in fuel::offers() {
            Tokens::call().setOffer(token, kind, Some(terms));
        }
        // The row settlement adds this receiver's fees to
        FeesOwed::open(fee_receiver);

        let mut pricing = CapacityPricing::get_assert(Disk);
        pricing.reduce_reserve_budget(pricing.max_reserve - max_supply);
        // (The price of disk has just fallen by the ratio of the two
        // budgets: the index does not average across that, and no bar
        // spans it.)
        DiskSurge::restart_index();
        crate::tables::candles::restart();
    }

    /// Get the account that receives all resource billing fees
    #[action]
    fn get_fee_receiver() -> Option<AccountNumber> {
        BillingConfig::get().map(|c| c.fee_receiver)
    }

    /// The `tokens` token resources are billed in; nothing before `init_billing`.
    #[action]
    fn get_billing_token() -> Option<u32> {
        BillingConfig::get().map(|c| c.token)
    }

    /// Pays the fees collected since the last payment into the escrow held for
    /// the account they were collected for: one `tokens` transfer per account
    /// owed. Anybody may call it, whenever they like; the fee receiver calls it
    /// before withdrawing. Settling a transaction only adds to what is owed,
    /// so that a transaction moves tokens once, for its payer, and not again
    /// for the fees.
    #[action]
    fn pay_fees() {
        FeesOwed::pay_all();
    }

    /// The fees collected for `receiver` and not yet paid into its escrow.
    /// Told to `receiver` alone: what an account is owed is its own.
    #[action]
    fn get_fees_owed(receiver: AccountNumber) -> Quantity {
        assert_eq!(
            get_sender(),
            receiver,
            "Unauthorized: an account's fees owed are told to that account"
        );
        Quantity::new(FeesOwed::owed(receiver))
    }

    /// Set the virtual server specs
    ///
    /// These are effectively the minimum specs that any node that participates
    /// in the network must have available.
    #[action]
    fn set_specs(specs: ServerSpecs) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");

        ServerSpecs::set(&specs);
        NetworkSpecs::update();
    }

    /// These variables change how the network specs are derived from the server
    /// specs.
    ///
    /// The "network specs" are the specifications of the server as perceived by
    /// a user of the network, which is not the same as the specs needed by each
    /// of the actual nodes. Only a subset of the nodes resources are available for
    /// use by users of the network to account for other overhead and system
    /// functionality.
    ///
    /// The service itself sends this. REFUSED, each in words of its own:
    /// * a block replay factor of 0 (`Block replay factor must be greater
    ///   than 0`): both of a block's capacities are divided by it;
    /// * a share of the second for the system (`per_block_sys_cpu_ns`)
    ///   that leaves a block less than 1 ns of CPU after the division by
    ///   the replay factor (`per_block_sys_cpu_ns leaves the network no
    ///   CPU time`): the first call of the service in every block
    ///   divides by that capacity;
    /// * a share, or a replay factor, that leaves a block a CPU capacity
    ///   under the least, 50 ms (`Block CPU capacity must be at least
    ///   50000000 ns`): with billing on no transaction's time limit is
    ///   more than that capacity, the limit of the one that sets these
    ///   variables among them (`NetworkSpecs::MIN_BLOCK_CPU_NS`);
    /// * a share, or a replay factor, that leaves a block less CPU than
    ///   the CPU billable unit as it is stored (`CPU billable unit must
    ///   not be more than the block CPU capacity`): a transaction's time
    ///   limit counts the whole units that fit a block
    ///   (`NetworkSpecs::check_cpu_unit`);
    /// * an objective and a subjective storage allotment that are
    ///   together more than the server's storage, or whose sum passes 64
    ///   bits (`Total storage allocation must not exceed available server
    ///   storage`).
    #[action]
    fn set_network_variables(variables: NetworkVariables) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");

        NetworkVariables::set(&variables);
        NetworkSpecs::update();

        CapacityPricing::get_assert(Disk)
            .set_capacity(NetworkSpecs::get_assert().obj_storage_bytes);
    }

    /// Enable the billing system
    #[action]
    fn enable_billing() {
        assert_eq!(get_sender(), get_service(), "Unauthorized");

        BillingConfig::enable();
    }

    /// Returns whether the billing system has been enabled
    #[action]
    fn is_billing_enabled() -> bool {
        BillingConfig::get().map(|c| c.enabled).unwrap_or(false)
    }

    // Fuel is bought with a `tokens` transfer, by anybody for anybody, to
    // `vserver.<account>.fuel` (or to a named reserve of it;
    // `psibase::services::virtual_server::fuel_address`). This service
    // takes no part in it and is not told: what is bought waits in the
    // escrow until the account's credit runs low, and is then taken whole.

    /// Takes what waits in the fuel escrow the running transaction is billed
    /// to into its credit now (a `tokens` transfer into the escrow earlier in
    /// the same transaction), so that the transaction's CPU limit is raised
    /// to what that fuel affords.
    ///
    /// Never needed for the purchase to count: when a transaction costs more
    /// than its payer's credit, the escrow is taken before anything is
    /// refused. The CPU limit is the one thing that is set ahead of the
    /// work, from the credit, and nothing calls this service when a transfer
    /// lands.
    #[action]
    fn refresh_res() {
        let Some(payer) = tx_cache::billable::billed() else {
            return;
        };
        let Some(config) = BillingConfig::get_enabled() else {
            return;
        };
        balance_cache::take_escrow(config.token, &payer);
        set_run_limit(Some(cpu_limit(&config, payer.0, payer.1)));
    }

    /// Empties the sender's named reserve `sub_account` into the sender's main
    /// credit: what waits in the reserve's escrow and what is left of the
    /// reserve's credit. An empty reserve is not kept: its rows go.
    #[action]
    fn del_res_sub(sub_account: String) {
        let Some(config) = BillingConfig::get() else {
            return;
        };
        let sender = get_sender();
        assert!(!sub_account.is_empty(), "Sub-account cannot be empty");

        // Cannot delete a sub-account that has pending billing
        assert_eq!(
            false,
            balance_cache::has_pending(sender, Some(sub_account.clone())),
            "cannot delete a sub-account that has pending billing this transaction",
        );

        // `config` was read at the top and is used again after the transfer
        // below (for the CPU limit), where it used to be read anew. That is
        // sound while a `tokens` transfer calls nobody who could change the
        // billing configuration: the billing token is never proxied, and
        // `init_billing` / `enable_billing` take this service itself as the
        // sender.
        if balance_cache::close_reserve(config.token, sender, sub_account) != 0 {
            refresh_cpu_limit(&config, sender, None);
        }
    }

    /// Register or update the sender as a resource provider.
    ///
    /// The sender must be an active producer with a non-empty candidate endpoint.
    /// `app` must be a valid app subdomain local to this node (begins with `x-`).
    /// `accepted` must be non-empty. Each currency code is free-form, at most 6
    /// characters, and stored lowercase.
    #[action]
    fn reg_res_provider(app: AccountNumber, accepted: Vec<String>) {
        ResourceProvider::register(app, accepted);
    }

    /// Remove the sender's resource provider registration, if any.
    #[action]
    fn unreg_res_provider() {
        ResourceProvider::unregister();
    }

    /// Allows the sender to specify one of their sub-accounts as the billable account for
    /// the current transaction.
    ///
    /// This will only succeed if the sender has already been set by `Transact` to be the
    /// billable account.
    #[action]
    fn bill_to_sub(sub_account: String) {
        let billable_account =
            tx_cache::billable::get_billable_account().expect("Billable account not set");

        assert!(
            !sub_account.is_empty(),
            "Billable sub-account cannot be empty"
        );

        let sender = get_sender();

        // A reserve is an escrow of the token service, which opens with the first
        // transfer into it: one nobody has paid into holds nothing, and is billed
        // like any other that holds too little.
        tx_cache::billable::set_sub(sender, sub_account.clone());

        // Warning: a reserve whose credit is low has its escrow taken here, which
        // calls into the tokens service, which is not re-entrant. Therefore
        // tokens may not use `bill_to_sub`.
        if sender == billable_account {
            set_run_limit(get_cpu_limit(sender, Some(sub_account.clone())));
        }
    }

    /// Allows the sender to manage the behavior of client-side tooling with respect to the
    /// automatic management of the sender's resource buffer.
    ///
    /// If `config` is None, the account will use a default configuration
    #[action]
    fn conf_buffer(config: Option<BufferConfig>) {
        UserSettings::get(get_sender()).configure_buffer(config);
    }

    /// Returns the current cost of a typically sized resource buffer
    #[action]
    fn std_buffer_cost() -> Quantity {
        Quantity::new(UserSettings::get_default_buffer_capacity())
    }

    /// Set the network bandwidth pricing thresholds
    ///
    /// Configures the idle and congested thresholds used by the pricing algorithm
    /// for network bandwidth billing. These thresholds are ppm values representing
    /// the fraction of total available bandwidth (e.g. 45_0000 = 45%, 55_0000 = 55%).
    ///
    /// Below the idle threshold, the price of network bandwidth will decrease.
    /// Above the congested threshold, the price of network bandwidth will increase.
    ///
    /// # Arguments
    /// * `idle_ppm` - Threshold below which the network is considered idle (ppm)
    /// * `congested_ppm` - Threshold above which the network is considered congested (ppm)
    #[action]
    fn net_thresholds(idle_ppm: u32, congested_ppm: u32) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        RateLimitPricing::get_assert(Net).set_thresholds(idle_ppm, congested_ppm);
    }

    /// Set the network bandwidth price change rates
    ///
    /// Configures the rate at which the network bandwidth price increases when
    /// congested and decreases when idle.
    ///
    /// # Arguments
    /// * `doubling_time_sec` - Time it takes to double the price when congested
    /// * `halving_time_sec` - Time it takes to halve the price when idle
    ///
    /// Each is over 0 and at most 1,386,294 seconds (some 16 days). A
    /// rate is kept in whole parts per million a second: a longer time
    /// would make a rate of 0, with which the price would never move
    /// that way, and is refused.
    ///
    /// THE HALVING TIME IS AT MOST 3,818 SECONDS (gofractally/psibase#3478),
    /// where it was 1,386,294. A price falls in a loop of one round a
    /// second, where the figures are brought up in a block's first
    /// billed transaction, and the longest fall there is, from the
    /// largest price to the lowest, may make no more than 200,000 rounds
    /// (`adjuster::MAX_FALL_ROUNDS`). At 3,818 seconds it makes 199,580;
    /// at the 1,800 of `init`, 96,283. A longer time is refused: `halving
    /// time must be short enough that the price falls from its highest
    /// to its lowest in at most 200000 steps`. That limit on what a
    /// network may choose is made by the loop, and by nothing else.
    #[action]
    fn net_rates(doubling_time_sec: u32, halving_time_sec: u32) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        RateLimitPricing::get_assert(Net).set_change_rates(doubling_time_sec, halving_time_sec);
    }

    /// Sets the number of blocks over which to compute the average network usage.
    /// This average usage is compared to the network capacity (every block) to determine
    /// the price of network bandwidth.
    #[action]
    fn net_blocks_avg(num_blocks: u8) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        assert!(num_blocks > 0, "Number of blocks must be greater than 0");
        RateLimitPricing::get_assert(Net).set_num_blocks_to_average(num_blocks);
    }

    /// Sets the size of the billable unit of network bandwidth.
    ///
    /// This unit is also the minimum amount billed for bandwidth in a single transaction.
    /// 0 is refused (`Billable unit must be greater than 0`): use is
    /// divided by the unit. The service itself sends this.
    #[action]
    fn net_min_unit(bits: u64) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        RateLimitPricing::get_assert(Net).set_billable_unit(bits);
    }

    /// Returns the current cost (in billing tokens) of consuming the specified amount of network
    /// bandwidth
    #[action]
    fn get_net_cost(bytes: u64) -> Quantity {
        let bits = bytes
            .checked_mul(8)
            .unwrap_or_else(|| abort_message("get_net_cost: overflow"));
        let Some(pricing) = RateLimitPricing::get(Net) else {
            return Quantity::new(0);
        };

        let billable_unit = pricing.get_billable_unit();
        let amount_units = bits.div_ceil(billable_unit);

        let cost = pricing
            .price()
            .checked_mul(amount_units)
            .unwrap_or_else(|| abort_message("get_net_cost: overflow"));
        Quantity::new(cost)
    }

    /// Set the CPU pricing thresholds
    ///
    /// Configures the idle and congested thresholds used by the pricing algorithm
    /// for CPU billing. These thresholds are ppm values representing
    /// the fraction of total available CPU (e.g. 45_0000 = 45%, 55_0000 = 55%).
    ///
    /// Below the idle threshold, the price of CPU will decrease.
    /// Above the congested threshold, the price of CPU will increase.
    ///
    /// # Arguments
    /// * `idle_ppm` - Threshold below which the network is considered idle (ppm)
    /// * `congested_ppm` - Threshold above which the network is considered congested (ppm)
    #[action]
    fn cpu_thresholds(idle_ppm: u32, congested_ppm: u32) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        RateLimitPricing::get_assert(Cpu).set_thresholds(idle_ppm, congested_ppm);
    }

    /// Set the CPU price change rates
    ///
    /// Configures the rate at which the CPU price increases when
    /// congested and decreases when idle.
    ///
    /// # Arguments
    /// * `doubling_time_sec` - Time it takes to double the price when congested
    /// * `halving_time_sec` - Time it takes to halve the price when idle
    ///
    /// Each is over 0 and at most 1,386,294 seconds (some 16 days). A
    /// rate is kept in whole parts per million a second: a longer time
    /// would make a rate of 0, with which the price would never move
    /// that way, and is refused.
    ///
    /// THE HALVING TIME IS AT MOST 3,818 SECONDS (gofractally/psibase#3478),
    /// where it was 1,386,294. A price falls in a loop of one round a
    /// second, where the figures are brought up in a block's first
    /// billed transaction, and the longest fall there is, from the
    /// largest price to the lowest, may make no more than 200,000 rounds
    /// (`adjuster::MAX_FALL_ROUNDS`). At 3,818 seconds it makes 199,580;
    /// at the 1,800 of `init`, 96,283. A longer time is refused: `halving
    /// time must be short enough that the price falls from its highest
    /// to its lowest in at most 200000 steps`. That limit on what a
    /// network may choose is made by the loop, and by nothing else.
    #[action]
    fn cpu_rates(doubling_time_sec: u32, halving_time_sec: u32) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        RateLimitPricing::get_assert(Cpu).set_change_rates(doubling_time_sec, halving_time_sec);
    }

    /// Sets the number of blocks over which to compute the average CPU usage.
    /// This average usage is compared to the network capacity (every block) to determine
    /// the price of CPU.
    #[action]
    fn cpu_blocks_avg(num_blocks: u8) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        assert!(num_blocks > 0, "Number of blocks must be greater than 0");
        RateLimitPricing::get_assert(Cpu).set_num_blocks_to_average(num_blocks);
    }

    /// Sets the size of the billable unit of CPU time.
    ///
    /// This unit is also the minimum amount billed for CPU in a single transaction.
    /// 0 is refused (`Billable unit must be greater than 0`): use is
    /// divided by the unit. A unit over a block's CPU capacity is
    /// refused (`CPU billable unit must not be more than the block CPU
    /// capacity`): a transaction's time limit counts the whole units
    /// that fit a block, and none would (`NetworkSpecs::check_cpu_unit`).
    /// A unit of exactly the capacity is taken. The service itself sends
    /// this.
    #[action]
    fn cpu_min_unit(ns: u64) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        let mut pricing = RateLimitPricing::get_assert(Cpu);
        // (Both are there once the service has started: `startBilling`
        // writes the capacity, and the pricing row where `init` has not.)
        NetworkSpecs::check_cpu_unit(ns, NetworkSpecs::get_assert().cpu_ns);
        pricing.set_billable_unit(ns);
    }

    /// Sets the processor time one unit of a transaction's stated proof gas
    /// is billed as, in picoseconds (`endTransaction`). 0 bills nothing for
    /// proofs. The service itself sends this, as it sends the other
    /// settings of CPU pricing.
    ///
    /// Until it is set the rate is `claim_gas::DEFAULT_PICOSECONDS_A_UNIT`,
    /// which the first settings write (`init`, `startBilling`).
    #[action]
    fn cpu_proof_rate(ps_per_unit: u64) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        RateLimitPricing::get_assert(Cpu).set_proof_ps_per_unit(ps_per_unit);
    }

    /// Returns the current cost (in billing tokens) of consuming the specified amount of
    /// CPU time
    #[action]
    fn get_cpu_cost(ns: u64) -> Quantity {
        let Some(pricing) = RateLimitPricing::get(Cpu) else {
            return Quantity::new(0);
        };

        let billable_unit = pricing.get_billable_unit();
        let amount_units = ns.div_ceil(billable_unit);

        let cost = pricing
            .price()
            .checked_mul(amount_units)
            .unwrap_or_else(|| abort_message("get_cpu_cost: overflow"));
        Quantity::new(cost)
    }

    fn to_i64(amount: u64, context: &str) -> i64 {
        i64::try_from(amount).unwrap_or_else(|_| abort_message(&format!("{} overflow", context)))
    }

    /// Reduce the disk-pricing reserve budget by `delta_supply`.
    ///
    /// The reserve budget caps the billing tokens that may be sold into the disk-pricing
    /// relay. Reducing it lowers the spot price of disk.
    #[action]
    fn reduce_disk_budget(delta_supply: Quantity) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        CapacityPricing::get_assert(Disk).reduce_reserve_budget(delta_supply.value);
    }

    /// What taking `bytes` billed bytes of disk from the market costs the
    /// SENDER now, in all: the curve's price, the network surge fee and
    /// the sender's own surge fee. It is what `buy_disk(bytes)` charges,
    /// and what a root action of a transaction of the sender's that
    /// stores `bytes` more than it removes is charged when the sender has
    /// no reserved disk, at an unchanged curve. A row's billed bytes are
    /// `psibase::storage_cost(key, value)`, not its
    /// key and value. The split is in the query `diskQuote`.
    #[action]
    fn get_disk_cost(bytes: u64) -> Quantity {
        let Some(pricing) = CapacityPricing::get(Disk) else {
            return Quantity::new(0);
        };
        Quantity::new(
            DiskRows::open(pricing, false)
                .price(get_sender(), bytes)
                .total(),
        )
    }

    /// What giving back `bytes` of the SENDER's reserved disk
    /// (`sell_disk(bytes)`) pays now: the lesser of their share of the
    /// reservation's cost basis less the give-back fee, and what the curve
    /// releases for them. Nothing for bytes the sender has not reserved.
    #[action]
    fn disk_ref_quote(bytes: u64) -> Quantity {
        let Some(pricing) = CapacityPricing::get(Disk) else {
            return Quantity::new(0);
        };
        Quantity::new(
            DiskRows::open(pricing, false)
                .give_back_quote(get_sender(), bytes)
                .1,
        )
    }

    /// The three numbers of the curve a stored row is counted by, to
    /// show. They are informative: what a row costs is
    /// `psibase::storage_cost(key, value)`, fixed in the node's code.
    #[action]
    fn get_storage_cost() -> StorageCost {
        StorageCost::default()
    }

    /// RESERVE: the sender buys `bytes` of disk from the market and holds
    /// them unused. Its reservation grows by `bytes` and its cost basis by
    /// the curve's price; the sender's fuel pays that and the surge fee,
    /// which is in no cost basis and is never returned. Fails if the
    /// sender's fuel does not cover it.
    #[action]
    fn buy_disk(bytes: u64) {
        let config = BillingConfig::get_enabled()
            .unwrap_or_else(|| abort_message("buy_disk: billing is not enabled"));
        let _ = config;
        disk::buy(get_sender(), bytes);
    }

    /// GIVE BACK: the sender returns `bytes` of its reserved disk to the
    /// market. Its fuel is credited the lesser of their share of the cost
    /// basis less the give-back fee and what the curve releases; the rest
    /// of what the curve releases is the fee receiver's.
    #[action]
    fn sell_disk(bytes: u64) {
        BillingConfig::get_enabled()
            .unwrap_or_else(|| abort_message("sell_disk: billing is not enabled"));
        disk::sell(get_sender(), bytes);
    }

    /// The disk `user` has reserved, what it stands for, and the account's
    /// own average of bytes taken from the market. Told to `user` alone.
    #[action]
    fn get_disk_account(user: AccountNumber) -> DiskAccount {
        assert_eq!(
            get_sender(),
            user,
            "Unauthorized: an account's disk is told to that account"
        );
        DiskAccountRow::get(user)
            .map(|row| row.told(&DiskPool::get()))
            .unwrap_or_default()
    }

    /// The disk price index: the spot price of disk averaged over a
    /// trailing window, with the running sum it is taken from. For any
    /// service.
    #[action]
    fn get_disk_index() -> DiskIndex {
        DiskSurge::get_assert().index(CapacityPricing::get_assert(Disk).spot())
    }

    /// The parameters of disk reservations, the surge fee and the index.
    #[action]
    fn get_disk_params() -> DiskParams {
        disk::params()
    }

    /// Sets the parameters of disk reservations, the surge fee and the
    /// index, all at once. The service itself sends this.
    #[action]
    fn set_disk_params(params: DiskParams) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        disk::set_params(&params);
    }

    /// THE SETTLEMENT OF A TRANSACTION (`endTransaction` of the billing
    /// interface), called by `Transact` once, at its end
    /// (gofractally/psibase#2437): the transaction's size, the time it ran
    /// and what it stored are charged, every payer's credit is lowered by
    /// what the transaction cost it, and it is told.
    ///
    /// THE SIZE AND THE TIME are charged where this service was started
    /// in the transaction (`startTransaction`), to the payer it was
    /// started with, or to the reserve of it that was named since
    /// (`bill_to_sub`):
    ///
    /// * the size is the length of the packed transaction, as the start
    ///   was told it;
    /// * `usage.cpuNs` is the time the transaction's own run took. The
    ///   gas the transaction STATES for the checks of its claims (told
    ///   at the start, in the units a run is counted in, whatever the
    ///   checks used; 0 for a transaction with no claim:
    ///   doc/consensus/claims-build.md, 4.7) is billed with it. The node
    ///   checks proofs outside the transaction's run, so their time is
    ///   in no `cpuNs`: the stated gas is billed for it, as processor
    ///   time at the rate of the CPU pricing row (`cpu_proof_rate`),
    ///   ADDED to `cpuNs` and priced with it (`claim_gas::billed_time`:
    ///   the product in 128 bits, up to a nanosecond). The sum counts as
    ///   the block's use of CPU and is what the payer's billing event
    ///   says. No row is read or written and no call made that a
    ///   transaction with no claim does not cause.
    ///
    /// NOTHING IS BILLED AT A CAP AND NO SUM WRAPS. This action fails, and
    /// the transaction with it:
    /// * with `Consumed CPU overflow` for a sum above 2^63 - 1 ns: the
    ///   service refuses a time that does not fit a signed 64-bit number;
    /// * with `CPU usage overflow` where the price of the sum does not fit
    ///   64 bits: its billable units, rounded up, times the price of now;
    /// * with `CPU usage of the block overflow` where the sum would take
    ///   the time billed in the block past 2^64 - 1 ns.
    ///
    /// Only a chain's own settings reach any of the three: no stated gas
    /// does at the default rate.
    ///
    /// `usage.storedByAction` is what each of the transaction's root
    /// actions stored, as the node counted it between two readings
    /// `Transact` took: the bytes its writes added to objective state and
    /// the bytes they removed. What this service stored itself inside an
    /// action is taken off that action's figure first
    /// (`tx_cache/started.rs`). The payer (the billable account, or the
    /// reserve of it the transaction is billed to) is charged ONCE, on
    /// the capacity curve, for the net of the two, or refunded once for a
    /// net decrease, less the refund fee. The order of the writes does
    /// not matter, and a transaction that removes a row and adds another
    /// of the same cost pays nothing. The write-only bytes are recorded in
    /// the payer's billing event and not charged.
    ///
    /// `usage.systemStored` is what the system's own bookkeeping stored (a
    /// credit row made when an escrow was taken at the start, the record
    /// of the transaction, what blocks' starts stored since the last
    /// end, and what the settlement before stored itself: a credit or
    /// disk account row it made): accounted on the capacity curve,
    /// charged to nobody.
    ///
    /// `usage.calledServices` (the services that ran in the transaction)
    /// IS TAKEN AND NOTHING IS DONE WITH IT (the owner, 2026-12-28:
    /// "psibase will do nothing with it"; a network's own billing
    /// service may).
    ///
    /// A transaction with no billable account (the boot's, and one this
    /// service was named in) is charged to nobody: all it stored is
    /// accounted on the curve alone. A transaction that fails is not
    /// settled and leaves nothing.
    #[action]
    fn endTransaction(usage: TransactionUsage) {
        assert_eq!(
            get_sender(),
            Transact::SERVICE,
            "[endTransaction] Unauthorized"
        );
        // (The stretch of the call back is over: before anything else.)
        let started = tx_cache::started::end();
        crate::figures::bring_up();

        let TransactionUsage {
            cpuNs: cpu_ns,
            systemStored: mut system,
            storedByAction: mut storage,
            calledServices: _,
        } = usage;

        if let Some(started) = &started {
            let user = started.payer;
            let sub = tx_cache::billable::get_sub(user);

            // The size: charged WHERE THE TIME AND THE DISK ARE, to the
            // reserve the transaction is billed to if one was named
            // (`bill_to_sub`), and to the payer's own fuel otherwise.
            // ONE RULE, whoever named the reserve and when: the payer's
            // auth service in the check of the first action's authority
            // (a credential's reserve, named by `credential`), or an
            // action of the payer's own. A transaction billed to a
            // reserve is paid by that reserve, all of it.
            //
            // (It was the payer's own fuel whatever was named, from the
            // day the size was charged here at the end: a transaction a
            // credential signs was then refused for its bytes wherever
            // `cred-sys` held no fuel of its own, though the
            // credential's reserve had been paid for them. While the
            // size had a call of its own, after the check of the first
            // authority and before the first action, a reserve named in
            // that check paid it and one named by an action did not.)
            let amount_bytes = started.net_bytes as u64;
            let amount_bits = amount_bytes.checked_mul(8).expect("network usage overflow");
            let raw_cost = RateLimitPricing::get_assert(Net).consume(amount_bits);
            let amount = to_i64(amount_bytes, "Consumed network bandwidth");
            bill_rate_limited(Net, user, sub.clone(), amount, raw_cost);

            // The time, and the stated gas with it
            let mut pricing = RateLimitPricing::get_assert(Cpu);
            let billed_ns = psibase::claim_gas::billed_time(
                cpu_ns,
                started.claim_gas,
                pricing.proof_ps_per_unit,
            );
            let raw_cost = pricing.consume(billed_ns);
            let amount = to_i64(billed_ns, "Consumed CPU");
            bill_rate_limited(Cpu, user, sub, amount, raw_cost);

            (storage, system) = tx_cache::started::taken_off(started, storage, system);
        }

        billing::settle_storage(&storage, &system);
        billing::reconcile();
    }

    /// The fuel `user` has, and what waits in its fuel escrow to be taken
    /// into it at the next refill: two figures. Told to `user` alone, as
    /// the query's `userResources` is: an account's balance is its own
    /// (gofractally/psibase#2113). Nothing on chain needs another
    /// account's: billing reads the table inside this service.
    #[action]
    fn get_resources(user: AccountNumber) -> Fuel {
        assert_eq!(
            get_sender(),
            user,
            "Unauthorized: an account's fuel is told to that account"
        );
        Fuel {
            fuel: UserSettings::get_credit(user, &None),
            escrow: UserSettings::get_escrow(user, &None),
        }
    }

    /// Whether the block `block` names can hold another transaction:
    /// whether the bandwidth used in it is under a block's capacity
    /// (`canPushTransaction` of the billing interface; the queue service
    /// asks, outside consensus, with the block it is filling).
    ///
    /// BY THE ROW AS IT IS STORED, and it stores nothing. The use counted
    /// there is of the block the figures are of (`figures.rs`); where
    /// that is an earlier block than the one asked about, nothing has
    /// been used in that one yet: nobody reports a block's start to this
    /// service, and a full block followed by an empty one would else
    /// answer "full" for good. One read beside the row's: the disk
    /// pricing row, which names the block.
    #[action]
    fn canPushTransaction(block: QueueQuestion) -> bool {
        let Some(mut net) = RateLimitPricing::stored(Net) else {
            return true;
        };
        if crate::figures::stored_before(block.blockNum) {
            net.current_usage = 0;
        }
        !net.is_full()
    }

    /// THE ONE CALL BACK of the billing interface: another CPU limit for
    /// the transaction being run (`transact::setTransactionLimits`),
    /// nothing named for `transact`'s default again. Only in the stretch
    /// of a transaction this service was started with, where `transact`
    /// takes it; anywhere else nothing is called (a boot's transaction
    /// has no limit to set).
    fn set_run_limit(run_ns: Option<u64>) {
        if !tx_cache::started::in_stretch() {
            return;
        }
        Transact::call().setTransactionLimits(TransactionLimits { runNs: run_ns });
    }

    // Gets the CPU limit (in ns) for the specified account
    //
    // Returns None if there is no limit for the specified account
    /// A transaction's CPU limit is what the balance it is billed to can
    /// afford. The limit is set when the transaction starts; when that balance
    /// changes while the transaction runs, the limit has to follow, or a
    /// transaction that funds itself part-way is still stopped at what it
    /// could afford before. Does nothing unless `account`/`sub_account` is the
    /// balance the running transaction is billed to.
    ///
    /// `config` is the billing configuration, already read by the caller.
    fn refresh_cpu_limit(
        config: &BillingConfig,
        account: AccountNumber,
        sub_account: Option<String>,
    ) {
        if !tx_cache::billable::is_billed(account, &sub_account) {
            return;
        }
        let limit = config
            .enabled
            .then(|| cpu_limit(config, account, sub_account));
        set_run_limit(limit);
    }

    fn get_cpu_limit(account: AccountNumber, sub_account: Option<String>) -> Option<u64> {
        BillingConfig::get_enabled().map(|config| cpu_limit(&config, account, sub_account))
    }

    /// Charges `raw_cost` for `amount` of a rate-limited resource to `user` if
    /// billing is enabled. The billing configuration is read once, for both
    /// whether to bill and the token to bill in.
    fn bill_rate_limited(
        resource: ResourceType,
        user: AccountNumber,
        sub: Option<String>,
        amount: i64,
        raw_cost: u64,
    ) {
        let Some(config) = BillingConfig::get_enabled() else {
            return;
        };
        balance_cache::used(user, sub.clone(), resource, amount);
        accrual::rate_limited::consume(config.token, resource, user, sub, raw_cost);
    }

    /// The CPU limit while billing is enabled: what the payer's fuel
    /// affords. A payer whose fuel affords less CPU than a block holds is
    /// refilled from its escrow first (the start-of-transaction refill).
    /// `config` is the billing configuration, already read by the caller.
    fn cpu_limit(
        config: &BillingConfig,
        account: AccountNumber,
        sub_account: Option<String>,
    ) -> u64 {
        let payer = (account, sub_account);
        let cpu_pricing = RateLimitPricing::get_assert(Cpu);
        let price_per_unit = cpu_pricing.price();
        let ns_per_unit = cpu_pricing.billable_unit;

        let block_cpu_ns = NetworkSpecs::get_assert().cpu_ns;
        // (Rounded down, and at least 1: every place that moves the unit
        // or the capacity refuses a unit over the capacity,
        // `NetworkSpecs::check_cpu_unit`. Nothing is corrected here.)
        let full_block_units = block_cpu_ns / ns_per_unit;
        balance_cache::prepare(
            config,
            &payer,
            full_block_units.saturating_mul(price_per_unit),
        );
        let res_balance = balance_cache::get_available(&payer);
        let affordable_units = res_balance / price_per_unit;
        let limit_units = min(full_block_units, affordable_units);
        // (At most `block_cpu_ns`: no more units than a block holds, each
        // of `ns_per_unit`.)
        let mut limit_ns = limit_units * ns_per_unit;

        // The purpose of adding "leeway" is to allow for some additional cpu time in which the
        //   user may increase their available CPU. As long as the cpu_time is updated before the leeway
        //   time expires, the transaction can proceed. The user is still billed for the full CPU time of
        //   the transaction at the end.
        const CPU_LEEWAY: u64 = 5_000_000u64; // 5 ms
        limit_ns = limit_ns.saturating_add(CPU_LEEWAY);
        limit_ns = min(limit_ns, block_cpu_ns);

        limit_ns
    }

    /// THE START OF A TRANSACTION (`startTransaction` of the billing
    /// interface), called by `Transact` once, before the first action's
    /// authority is checked: who pays (`start.payer`), the length of the
    /// packed transaction and the gas it states for the checks of its
    /// claims, which are kept for the end, and the block.
    ///
    /// THE ANSWER IS THE TRANSACTION'S CPU LIMIT: what the payer's fuel
    /// affords while billing is enabled, and none (`transact`'s default
    /// stays) while it is not. The payer's credit is read for it, and its
    /// escrow taken if the credit is low; what that writes is the
    /// system's own, as everything is that this action stores.
    ///
    /// THE FIGURES OF A BLOCK ARE BROUGHT UP TO THE BLOCK BEING BUILT
    /// HERE, in the first call a billed transaction makes
    /// (`figures::bring_up`; the two other calls of the interface begin
    /// with the same, which then finds nothing to do). Nobody reports a
    /// block's start to this service (gofractally/psibase#3478).
    ///
    /// WHAT IT COSTS. Two reads, of the node's status row and of the disk
    /// pricing row; no write and no call when the figures are of the
    /// block. (The two other calls, and each read and write of the
    /// figures' rows, make the same look: nothing is remembered of it,
    /// `figures.rs`.) The first billed transaction after a block's
    /// start pays the roll and its writes, which `transact` tells as
    /// the system's (`systemStored` of `endTransaction`): they are
    /// nobody's charge.
    /// The roll is
    /// bounded whatever the number of blocks passed and whatever the
    /// time: at most 10,028 single steps for each of the three figures
    /// (`roll::MOST_SINGLE_STEPS`) and a closed step in each of the two
    /// parts it is taken in (`figures::brought_up`), and in them at
    /// most 210,031 rounds of an adjuster's fall for each of the three
    /// figures: 200,000 for the one fall there is to make
    /// (`adjuster::MAX_FALL_ROUNDS`, which the setters of the halving
    /// times hold), a round for each single step, and three. ITS TIME IS
    /// PART OF WHAT THE BLOCK'S FIRST PAYER IS BILLED, and runs under
    /// `transact`'s default run limit: the payer's limit is this
    /// action's answer.
    #[action]
    fn startTransaction(start: TransactionStart) -> TransactionLimits {
        assert_eq!(
            get_sender(),
            Transact::SERVICE,
            "[startTransaction] Unauthorized"
        );
        crate::figures::bring_up();

        let account = start.payer;
        tx_cache::billable::set_billable_account(account);

        let config = BillingConfig::get_enabled();
        if config.is_some() {
            // What the pool of freed bytes has accrued to the payer
            // becomes its reserved disk, before anything is charged.
            disk::redeem_at_start(account);
        }
        let limits = TransactionLimits {
            runNs: config.map(|config| cpu_limit(&config, account, None)),
        };
        // THE STRETCH BEGINS, last of all: what this action stored is the
        // system's by `transact`'s own count, and is not measured.
        tx_cache::started::begin(account, start.netBytes, start.claimGas);
        limits
    }

    /// The settings of billing events, in the billing token's smallest
    /// unit:
    ///
    /// * `history_price`: what an account that has its billing kept in the
    ///   history pays for each transaction's record. Paid to the fee
    ///   receiver. 0 until set.
    /// * `quiet_discount_ppm`: what is taken off the bandwidth and CPU
    ///   charges of an account that is sent no billing event, in parts per
    ///   million. 0 until set.
    #[action]
    fn set_billing_params(history_price: Quantity, quiet_discount_ppm: u32) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        BillingConfig::set_params(history_price.value, quiet_discount_ppm);
    }

    /// THE COMMISSION RATE: the part of the fees a payer pays that is for
    /// the payer's inviter, in parts per million; 100,000 until set, 0
    /// for no commission. What is already due is not changed. The service
    /// itself sends this.
    #[action]
    fn set_commission(rate_ppm: u32) {
        assert_eq!(get_sender(), get_service(), "Unauthorized");
        BillingConfig::set_commission(rate_ppm);
    }

    /// RECORDS THE INVITER OF A NEW ACCOUNT: the account that made the
    /// invite `account` was created through. From `invite` alone, in its
    /// `createAccount`, and only for an account that has no inviter: it
    /// is set once and never changed. The account's row is made here, as
    /// the system's own, if it has none.
    ///
    /// From then on a tenth (the commission rate) of the fees `account`
    /// pays is commission: counted in `account`'s own row as it is
    /// charged, and paid each time `account`'s fuel is refilled. Of what
    /// is paid, a tenth (the same rate) is for the inviter's own inviter,
    /// if it has one (copied here from the inviter's row, and never
    /// changed after), and the rest for `inviter`; each share half as
    /// fuel and half as tokens.
    #[action]
    fn set_inviter(account: AccountNumber, inviter: AccountNumber) {
        // (`invite`: the account of the Invite package, which is not in the base)
        assert_eq!(get_sender(), account!("invite"), "Unauthorized");
        // (A payment to the inviter must never fail: it is an account
        // that exists, and not this service, whose balance pays.)
        assert!(
            inviter != get_service() && Accounts::call().exists(inviter),
            "the inviter is not an account",
        );
        assert!(
            tx_cache::account::get(account).inviter.value == 0,
            "the account has an inviter",
        );
        // The inviter's own inviter, as the inviter's row has it now: one
        // row read, here and at no other time.
        let inviter2 = tx_cache::account::get(inviter).inviter;
        tx_cache::account::update(account, |row| {
            row.inviter = inviter;
            row.inviter2 = inviter2;
        });
        tx_cache::account::write(account, true);
    }

    /// The inviter of `account`, if it has one. For anyone.
    #[action]
    fn get_inviter(account: AccountNumber) -> Option<AccountNumber> {
        Some(tx_cache::account::get(account).inviter).filter(|inviter| inviter.value != 0)
    }

    /// The sender's choice of billing events:
    ///
    /// * 0 (the default): a UI event for each transaction it is billed for,
    ///   with the cost and the credit that remains. Nothing is kept by the
    ///   network; a client that is listening keeps its own record.
    /// * `BILLING_HISTORY`: a history event as well, with the same figures,
    ///   which the sender pays for (`set_billing_params`): for an account
    ///   used from several devices, or one that needs a record.
    /// * `BILLING_QUIET`: no event at all. The sender trusts the meter.
    ///
    /// The choice is kept in the sender's account row, which this makes,
    /// on the sender's account, if the sender has none yet.
    #[action]
    fn set_billing_events(events: u8) {
        assert!(
            events == 0 || events == BILLING_HISTORY || events == BILLING_QUIET,
            "billing events: 0 (a UI event), 1 (a history event as well) or 2 (none)",
        );
        let sender = get_sender();
        tx_cache::account::update(sender, |row| row.events = events);
        tx_cache::account::write(sender, false);
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        assert_eq!(
            get_sender(),
            psibase::services::http_server::SERVICE,
            "permission denied: serveSys only callable by http-server service",
        );

        None.or_else(|| serve_pql(&request, &crate::rpc::Query { user }))
            // The service's page, kept in Files (`site-store = "files"`):
            // asked of `r-ipfs` where that is installed.
            .or_else(|| {
                Accounts::call()
                    .exists(psibase::services::r_ipfs::SERVICE)
                    .then(|| serve_site(&request, "site"))
                    .flatten()
            })
    }

    /// What one transaction cost `account`, for an account that has its
    /// billing kept in the history (`set_billing_events`): the figures of
    /// the billing UI event. `cost` is negative when more was refunded than
    /// charged. Of one size, and its price is part of `cost`.
    #[event(history)]
    fn billed(
        account: AccountNumber,
        reserve: u8,
        net_bytes: u64,
        cpu_ns: u64,
        disk_bytes: i64,
        net_cost: u64,
        cpu_cost: u64,
        disk_cost: i64,
        cost: i64,
        credit: u64,
        disk_added: u64,
        disk_removed: u64,
        write_only_bytes: u64,
        disk_moved: u8,
        disk: DiskRecord,
    ) {
    }

    /// The state of the network's resources at the start of a block
    /// whose number is a multiple of 10. Disk figures are billed bytes;
    /// prices are in the billing token's smallest unit per MB (1,000,000
    /// bytes).
    ///
    /// OF EVERY SUCH BLOCK while a transaction is billed in every block.
    /// Where blocks pass without one, the transaction that ends the
    /// stretch emits ONE, for the newest such block passed, with that
    /// block's figures; the others passed have none (`figures.rs`).
    #[event(history)]
    fn block_summary(
        block_num: u32,
        time_sec: u32,
        net_usage_ppm: u32,
        cpu_usage_ppm: u32,
        disk_usage_ppm: u32,
        cpu_price: u64,
        net_price: u64,
        disk_used: u64,
        disk_reserved: u64,
        disk_pool: u64,
        disk_unpaid: u64,
        disk_capacity: u64,
        spot_price: u64,
        surge_fee: u64,
        surge_ppm: u64,
        disk_index: u64,
    ) {
    }

    /// A bar of the network's resources that has closed, of 2 hours, 8
    /// hours, a day and 4 days (`Candle`). The open bar of each is a row
    /// (`tables/candles.rs`).
    #[event(history)]
    fn candle2h(candle: Candle) {}
    #[event(history)]
    fn candle8h(candle: Candle) {}
    #[event(history)]
    fn candle1d(candle: Candle) {}
    #[event(history)]
    fn candle4d(candle: Candle) {}
}

#[cfg(test)]
mod tests;
