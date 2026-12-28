//! The billing service of the package set (`vserver`), AND THE INTERFACE
//! EVERY BILLING SERVICE ANSWERS (gofractally/psibase#3467).
//!
//! `transact` names no billing service in its code. It calls the account
//! its row names (`transact::setBillingService`), whatever service stands
//! there, with the actions listed here: the same names and the same
//! arguments whichever account that is. So a network writes a billing
//! service of its own against this list, and nothing of `transact`
//! changes for it. The rest of this file is `vserver`'s own.
//!
//! # What a billing service is called with
//!
//! The sender of each is the account `transact`, except the last. A call
//! that aborts fails the transaction it is made in.
//!
//! 1. `startBilling()`. THE START ACTION, the first call a service gets:
//!    made once, from inside `transact::setBillingService(account)`, in
//!    the same action, after the row that names the service is written.
//!    See "The start action" below.
//! 2. `prestartTx(actor: AccountNumber)`. Before anything of a
//!    transaction runs: the sender of its first action.
//! 3. `setBillableAcc(account: AccountNumber)`. Before the authority of
//!    the first action is checked: its sender, who pays.
//! 4. `useNetSys(user: AccountNumber, amount_bytes: u64)`. After that
//!    check: the payer, and the size of the packed transaction.
//! 5. `useCpuSys(user: AccountNumber, amount_ns: u64, proof_gas: u64)`.
//!    After the last action: the payer, the time the transaction's run
//!    took (`cpu-limit::getCpuTime`), and the gas the transaction states
//!    for the checks of its claims (0 with no claim).
//! 6. `finishTx(storage: Vec<StorageUsage>, system: StorageUsage)`. THE
//!    SETTLEMENT, once at the end of a transaction: what each root action
//!    stored, in order, and what the system stored on its own account.
//!    In a transaction of several actions that names the service,
//!    `storage` has an entry for the root action that named it and for
//!    each one after it. `system` holds, too, what blocks' starts stored
//!    since a transaction was last settled (see below).
//! 7. `sysStored(storage: StorageUsage)`. After the settlement: what the
//!    system stored since, told only where it is not zero net.
//! 8. `can_push_tx() -> bool`. Asked by the queue service (`r-transact`,
//!    which is the sender) before it offers a transaction to a block:
//!    whether the block has room for another. NOT ASKED for the one
//!    transaction that names the billing service (the next section).
//!
//! 2 to 5 are made for a transaction whose authority is checked: not for
//! the transactions of a chain's first block. 6 and 7 are made for every
//! transaction applied while the service is named, those too. None of 2
//! to 7 is made in the two transactions of the next section.
//!
//! WHAT A BILLING SERVICE STORES IN ANY CALL OF THE INTERFACE IS THE
//! SYSTEM'S OWN: no account is charged for it. 2, 3 and 4 are made before
//! a transaction's first action has returned: `transact` takes what the
//! service stored in them out of what that action is told to have stored,
//! and tells it in `system` of 6. What it stores in 5 and 6 is told in 7.
//! What it stores in 7, and in 1, is told to nobody: a service knows its
//! own rows. (So a service may bring its figures up to the block being
//! built in the first call a block makes of it, which is 2, and its rows
//! are nobody's charge.)
//!
//! WHAT THAT COSTS IN `vserver`. In 2, the first call of every billed
//! transaction: two reads, of the node's status row and of its disk
//! pricing row; no write and no call when its figures are of the block.
//! (It keeps no mark of having looked: each of its calls, and each read
//! and write of those figures, reads the two rows again, so what it
//! stores does not depend on what a node does with a service's memory
//! between two runs.)
//! The first billed transaction after a block's start pays the roll and
//! its writes, told as the system's. The roll is bounded whatever the
//! number of blocks passed and whatever the time: at most 10,028 single
//! steps and two closed steps for each of its three figures (the use of
//! bandwidth, of CPU, and the rate of taking disk), and in them at most
//! 210,031 rounds of a falling value's loop for each of the three
//! figures. ITS TIME IS PART OF WHAT THE BLOCK'S FIRST PAYER IS BILLED.
//! The rounds are held by what may be set: a halving time is at most
//! 3,818 seconds for the prices of bandwidth and CPU and 4,545 for the
//! disk surge (`net_rates`, `cpu_rates`, `set_disk_params`), where it
//! was 1,386,294; a fall from the largest value to the lowest is then
//! at most 200,000 rounds (96,283 and 158,241 at the defaults).
//!
//! # Two transactions call no billing service
//!
//! A call that aborts fails the transaction it is made in, and a billing
//! service is a network's own code. So that one that ABORTS IN ITS CALLS,
//! OR HAS NO CODE, can stop neither every block nor its own removal
//! (gofractally/psibase#3478), two transactions make none of the calls 2
//! to 7. Each is known by its form alone. (A service that DOES NOT RETURN
//! from a call is not held by this: the run in which the queue asks it
//! (8) has no time limit in either node program, and `setCpuLimit` has no
//! upper bound. gofractally/psibase#3507.)
//!
//! - THE NODE'S OWN TRANSACTION AT A BLOCK'S START. A billing service is
//!   not told that a block starts: `notifyBlock(block_num)` was that
//!   call, and is no call of the interface. A service reads the block's
//!   number and time itself (the node's status row, no call), at the
//!   first call it gets in a block, and does there what it does once a
//!   block, for the blocks that passed without a call too. WHAT THAT
//!   TRANSACTION STORED IS NOT LOST: `transact` keeps it, added and
//!   removed, in a row of its own, and hands it on in `system` of the
//!   next `finishTx`. (Most starts store nothing net. One stores where
//!   it is a chain's first, where it schedules a snapshot, and where the
//!   event indexer stores at its own start.) What it added to the
//!   write-only database is told to nobody.
//! - THE ONE TRANSACTION THAT NAMES THE BILLING SERVICE: exactly one
//!   action, `transact::setBillingService`, sent by the account
//!   `transact`. The service that is named is not called in it, and the
//!   clock (`cpu-limit::getCpuTime`) is not read; the service it names
//!   gets its start (1) and no other call. So a service that aborts in
//!   its calls, or has no code, can be taken away, and another named.
//!   The record of that transaction's application is written before its
//!   action runs, so a service that counts what the chain holds in its
//!   start has counted it; what the transaction stores after the start
//!   has returned (its tail, after the action) is told to nobody: it has
//!   no settlement. The same action from another sender, an action of
//!   that name on another service, or the action beside another one, is
//!   an ordinary transaction with all its calls.
//!   THE WAY OUT ON A BOOTED CHAIN IS THIS ONE TRANSACTION, SIGNED BY
//!   ENOUGH PRODUCERS: there `transact` answers to `root`, and `root` to
//!   the producers' strong threshold, so it carries the claims of that
//!   many producers' own accounts. A PROPOSAL IS NOT A WAY OUT: a
//!   proposal's own transactions are billed, and are stopped by the
//!   service they mean to remove.
//!   THE QUEUE SERVICE OFFERS IT TO A BLOCK FIRST AND ASKS NOBODY: once
//!   it has passed the checks of a push (its signatures and its trial
//!   run among them) it waits in a table of the queue's own, which the
//!   queue reads before it asks `can_push_tx` (8). A service that
//!   aborts in that call, or never says yes, holds back every other
//!   transaction and not this one. A NODE'S QUEUE OFFERS IT ONCE: where
//!   the block it was offered to is given up, the queue does not offer
//!   it again, and whoever sent it is not told: the same transaction
//!   pushed again queues nothing while the first waits, and is answered
//!   as a push that was taken is. Whoever sent it sends ANOTHER. ONE
//!   EXCEPTION: after the verify services change, the queue queues
//!   anew every transaction that waited before (`requeue`), this one
//!   with a new entry, and offers it again unless the chain has it.
//!   (And what the node program took from the queue and could not fit
//!   into its block is the node program's to keep: it offers that
//!   first to the next block it produces.) The order in which a node
//!   offers what it holds is the node's own and no rule of a block;
//!   `nextBillingSet` in the queue's source says the limits, and what
//!   a pusher is told at each level it waits for.
//!
//! # The start action
//!
//! `transact::setBillingService(account)` is sent by the account
//! `transact` alone. It writes the row and calls `startBilling` of that
//! account; if the call aborts, the set fails and nothing is named. The
//! service does not call `transact` to turn itself on, and it is not
//! told when it is no longer named: a set to none, or to another service,
//! calls nobody but the new one. NONE IS THE NULL ACCOUNT, in what is set
//! and in what `getBillingService` answers: a chain starts with none and
//! needs no billing service, and while none is named `transact` makes no
//! call of this list.
//!
//! A billing service holds its start action to this:
//!
//! - the sender is `transact`, or it aborts;
//! - `transact::getBillingService()` answers its own account, or it
//!   aborts. Asked from inside the start it does, because the row is
//!   written first; asked by hand later, it does only while the service
//!   is named. So nobody starts the service who did not name it.
//! - A SERVICE THAT KEEPS A COUNT OF WHAT THE CHAIN STORES TAKES IT HERE.
//!   `transact` reads the node's counters when the start action has
//!   RETURNED, and tells (`finishTx`, `sysStored`) of what is stored
//!   after that reading only. So the count must hold every byte that is
//!   stored when the action returns: what was there before, the row that
//!   names the service, and the rows the service writes in the action
//!   itself. Nothing is told twice and nothing falls between, in however
//!   many transactions an installer sends its list.
//!
//! # What a billing service may send
//!
//! - `transact::systemWrite(enable: bool)`: taken from the service that
//!   is named and from nobody else. What is stored between `true` and
//!   `false` is the system's own, charged to no payer (`finishTx`'s
//!   `system`).
//! - `transact::getBillingService() -> AccountNumber`: anybody may ask.
//!   The null account where none is named.
//! - `cpu-limit::setCpuLimit(limit_ns: Option<u64>)`, in the run mode
//!   `rpc`: another run limit for the transaction it is asked about
//!   (`setBillableAcc`), in the place of the default that `transact`
//!   armed for it (`transact::getRunLimit`: 200 ms until `transact` sets
//!   another; gofractally/psibase#3471). The limit set last holds,
//!   longer or shorter, and none leaves the default. `cpu-limit` takes a
//!   limit from the service that is named, and from nobody else.

use async_graphql::SimpleObject;

/// The specs of the virtual server and the specs required by each node
/// and are used to configure the network specs.
#[derive(
    Debug,
    Clone,
    SimpleObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct ServerSpecs {
    /// Amount of bandwidth capacity per second per server
    pub net_bps: u64,
    /// Amount of storage space in bytes per server
    pub storage_bytes: u64,
}

/// Variables that are used to derive the specs of the network from the server specs.
#[derive(
    Debug,
    Clone,
    SimpleObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct NetworkVariables {
    /// How much faster a node replays blocks compared to the live network
    pub block_replay_factor: u8,
    /// Amount of compute nanoseconds per second consumed by system functionality
    /// that is executed on each block (`on_block` callbacks, native consensus, etc.)
    pub per_block_sys_cpu_ns: u64,
    /// Amount of storage space in bytes allocated to objective state
    pub obj_storage_bytes: u64,
    /// Amount of storage space in bytes allocated to subjective (node-local) state
    pub subj_storage_bytes: u64,
}

/// Parameters related to the automatic management of an account resource buffer.
#[derive(
    Debug,
    Clone,
    SimpleObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct BufferConfig {
    /// A threshold (specified in integer percentage values) at or below which the client should
    /// attempt to automatically refill the account's resource buffer. A threshold of 0 means
    /// that the client should not attempt to automatically manage the account's buffer.
    pub threshold_percent: u8,
    /// The total capacity of the account's buffer used to reserve billing tokens.
    pub capacity: u64,
}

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
/// As physical resources (CPU, disk space, network bandwidth, etc.) are consumed, the
/// real-time price of the resource is billed to the user's reserved balance. Reserved system
/// tokens do not equate to any specific resource amounts, since it's dependent upon the spot
/// price of the consumed resource at the time of consumption.
///
/// Note that this service is unopinionated about how the user gets the billing tokens with
/// which to pay for the resources. This allows for networks wherein users' billing token
/// balances are distributed manually by a custodian, as well as networks wherein the
/// token is distributed by other means (e.g. proof of work, proof of stake, etc.).
///
/// To use:
/// 1 - Call `init`: Initialize the service. This will derive the network specs using the
///     default server specs.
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
/// Disk is bought from a constant-product curve whose state is two
/// figures: the collateral it holds (what was paid in less what was paid
/// out) and the bytes left. An account holds RESERVED disk: bytes it paid
/// for and does not use, with a cost basis.
///
/// * `buy_disk` reserves: bytes from the curve, at the curve's price and
///   the surge fee.
/// * A root action that stores more than it removes USES disk: from the
///   payer's reservation first, at no cost, then from the curve. What it
///   uses joins the payer's BYTES PAID FOR.
/// * A root action that removes more than it stores FREES disk: up to the
///   payer's bytes paid for, the bytes return to the payer's reservation,
///   at the payer's own average cost of its bytes in use. No tokens are
///   paid.
/// * Bytes a root action removes beyond its payer's bytes paid for go to
///   the POOL OF FREED BYTES: they are the credits of the accounts whose
///   rows another's transaction removed. Each deposit is divided among
///   all accounts in proportion to their bytes paid for, and an account's
///   share becomes its reserved disk at the start of its next
///   transaction, coming off its bytes paid for.
/// * `sell_disk` gives reserved bytes back: the account is paid the lesser
///   of their share of the cost basis less a tenth and what the curve
///   releases, never the market price. So no account takes more tokens
///   out of disk than it put in.
///
/// A byte nobody paid for (the first block's rows, the system's own
/// writes, anything while billing is off) moves the bytes left alone: the
/// price rises, and nothing is owed that is not held.
///
/// The surge fee is paid on bytes taken from the curve, on top of its
/// price: a network part, which rises while the network takes disk faster
/// than a target rate, and an account part, which an account pays while
/// its own average is over the allowance. It goes to the fee receiver, is
/// in no cost basis and is never returned.
///
/// The index is the spot price averaged over a trailing window
/// (`get_disk_index`).
#[crate::service(name = "vserver", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use super::{
        BufferConfig, Candle, DiskAccount, DiskIndex, DiskParams, DiskRecord, Fuel,
        NetworkVariables, ServerSpecs, StorageCost,
    };
    use crate::services::token_types::Quantity;
    use crate::*;

    /// The settings that need no exact point: the first prices of
    /// bandwidth and CPU, and the index of the billing events. Anybody
    /// may send it, at any time; it is done once. It makes no call of
    /// `transact` and does not start the service: `startBilling` does,
    /// which makes these settings too where they are not made.
    #[action]
    fn init() {
        unimplemented!()
    }

    /// THE START ACTION of the billing interface (the head of this file):
    /// the first call `transact` makes of a service it is told bills,
    /// from inside `transact::setBillingService`.
    ///
    /// This service counts here what the chain stores, and derives the
    /// network's specs and the disk curve from the count. It refuses any
    /// sender but `transact`, refuses where `transact` does not name it
    /// as the service that bills, and refuses a second start.
    #[action]
    fn startBilling() {
        unimplemented!()
    }

    #[pre_action(exclude(init, startBilling))]
    fn check_init() {
        unimplemented!()
    }

    /// Initializes the billing system
    ///
    /// Resources are billed in `token`, a token of the `tokens` service:
    /// there is no token of the network's, so the one this service takes is
    /// named here. The fees are collected for `fee_receiver` in an escrow
    /// this service holds for it ([`super::fees_address`]), from which it
    /// withdraws to its own balance when it likes; nothing is asked of it.
    ///
    /// After calling this action, the billing system is NOT yet enabled. The
    /// `enable_billing` action must be called explicitly to enable user billing.
    #[action]
    fn init_billing(fee_receiver: AccountNumber, token: u32) {
        unimplemented!()
    }

    /// Get the account that receives all resource billing fees
    #[action]
    fn get_fee_receiver() -> Option<AccountNumber> {
        unimplemented!()
    }

    /// The `tokens` token resources are billed in; nothing before
    /// `init_billing`.
    #[action]
    fn get_billing_token() -> Option<u32> {
        unimplemented!()
    }

    /// Pays the fees collected since the last payment into the escrow held for
    /// the account they were collected for ([`super::fees_address`]): one
    /// `tokens` transfer per account owed. Anybody may call it; the fee
    /// receiver calls it before withdrawing. Settling a transaction only adds
    /// to what is owed.
    #[action]
    fn pay_fees() {
        unimplemented!()
    }

    /// The fees collected for `receiver` and not yet paid into its escrow.
    #[action]
    fn get_fees_owed(receiver: AccountNumber) -> Quantity {
        unimplemented!()
    }

    /// Set the virtual server specs
    ///
    /// These are effectively the minimum specs that any node that participates
    /// in the network must have available.
    #[action]
    fn set_specs(specs: ServerSpecs) {
        unimplemented!()
    }

    /// These variables change how the network specs are derived from the server
    /// specs.
    ///
    /// The "network specs" are the specifications of the server as perceived by
    /// a user of the network, which is not the same as the specs needed by each
    /// of the actual nodes. Only a subset of the nodes resources are available for
    /// use by users of the network to account for other overhead and system
    /// functionality.
    #[action]
    fn set_network_variables(variables: NetworkVariables) {
        unimplemented!()
    }

    /// Enable the billing system
    #[action]
    fn enable_billing() {
        unimplemented!()
    }

    /// Returns whether the billing system has been enabled
    #[action]
    fn is_billing_enabled() -> bool {
        unimplemented!()
    }

    /// Takes what waits in the fuel escrow the running transaction is
    /// billed to into its credit now (a `tokens` transfer into the escrow
    /// earlier in the same transaction), so that the transaction's CPU
    /// limit is raised to what that fuel affords.
    ///
    /// Never needed for the purchase to count: when a transaction costs
    /// more than its payer's credit, the escrow is taken before anything is
    /// refused.
    #[action]
    fn refresh_res() {
        unimplemented!()
    }

    /// Empties the sender's named reserve `sub_account`
    /// (see [`super::fuel_address`]) into the
    /// sender's main credit: what waits in the reserve's escrow and what
    /// is left of the reserve's credit.
    #[action]
    fn del_res_sub(sub_account: String) {
        unimplemented!()
    }

    /// Register or update the sender as a resource provider.
    ///
    /// The sender must be an active producer with a non-empty candidate endpoint.
    /// `app` must be a valid app subdomain local to this node (begins with `x-`).
    /// `accepted` must be non-empty. Each currency code is free-form, at most 6
    /// characters, and stored lowercase.
    #[action]
    fn reg_res_provider(app: AccountNumber, accepted: Vec<String>) {
        unimplemented!()
    }

    /// Remove the sender's resource provider registration, if any.
    #[action]
    fn unreg_res_provider() {
        unimplemented!()
    }

    /// Allows the sender to specify one of their sub-accounts as the billable account for
    /// the current transaction.
    ///
    /// This will only succeed if the sender has already been set by `Transact` to be the
    /// billable account.
    #[action]
    fn bill_to_sub(sub_account: String) {
        unimplemented!()
    }

    /// Allows the sender to manage the behavior of client-side tooling with respect to the
    /// automatic management of the sender's resource buffer.
    ///
    /// If `config` is None, the account will use a default configuration
    #[action]
    fn conf_buffer(config: Option<BufferConfig>) {
        unimplemented!()
    }

    /// Returns the current cost of a typically sized resource buffer
    #[action]
    fn std_buffer_cost() -> Quantity {
        unimplemented!()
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
        unimplemented!()
    }

    /// Set the network bandwidth price change rates
    ///
    /// Configures the rate at which the network bandwidth price increases when
    /// congested and decreases when idle.
    ///
    /// # Arguments
    /// * `doubling_time_sec` - Time it takes to double the price when congested
    /// * `halving_time_sec` - Time it takes to halve the price when idle:
    ///   at most 3,818 seconds (the head of this file, "WHAT THAT COSTS
    ///   IN `vserver`")
    #[action]
    fn net_rates(doubling_time_sec: u32, halving_time_sec: u32) {
        unimplemented!()
    }

    /// Sets the number of blocks over which to compute the average network usage.
    /// This average usage is compared to the network capacity (every block) to determine
    /// the price of network bandwidth.
    #[action]
    fn net_blocks_avg(num_blocks: u8) {
        unimplemented!()
    }

    /// Sets the size of the billable unit of network bandwidth.
    ///
    /// This unit is also the minimum amount billed for bandwidth in a single transaction.
    #[action]
    fn net_min_unit(bits: u64) {
        unimplemented!()
    }

    /// Returns the current cost (in billing tokens) of consuming the specified amount of network
    /// bandwidth
    #[action]
    fn get_net_cost(bytes: u64) -> Quantity {
        unimplemented!()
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
        unimplemented!()
    }

    /// Set the CPU price change rates
    ///
    /// Configures the rate at which the CPU price increases when
    /// congested and decreases when idle.
    ///
    /// # Arguments
    /// * `doubling_time_sec` - Time it takes to double the price when congested
    /// * `halving_time_sec` - Time it takes to halve the price when idle:
    ///   at most 3,818 seconds (the head of this file, "WHAT THAT COSTS
    ///   IN `vserver`")
    #[action]
    fn cpu_rates(doubling_time_sec: u32, halving_time_sec: u32) {
        unimplemented!()
    }

    /// Sets the number of blocks over which to compute the average CPU usage.
    /// This average usage is compared to the network capacity (every block) to determine
    /// the price of CPU.
    #[action]
    fn cpu_blocks_avg(num_blocks: u8) {
        unimplemented!()
    }

    /// Sets the size of the billable unit of CPU time.
    ///
    /// This unit is also the minimum amount billed for CPU in a single transaction.
    #[action]
    fn cpu_min_unit(ns: u64) {
        unimplemented!()
    }

    /// Sets the processor time one unit of a transaction's stated proof gas
    /// is billed as, in picoseconds (`useCpuSys`). 0 bills nothing for
    /// proofs. The service itself sends this.
    #[action]
    fn cpu_proof_rate(ps_per_unit: u64) {
        unimplemented!()
    }

    /// Returns the current cost (in billing tokens) of consuming the specified amount of
    /// CPU time
    #[action]
    fn get_cpu_cost(ns: u64) -> Quantity {
        unimplemented!()
    }

    /// Reduce the disk-pricing reserve budget by `delta_supply`.
    ///
    /// The reserve budget caps the billing tokens that may be sold into the disk-pricing
    /// relay. Reducing it lowers the spot price of disk.
    #[action]
    fn reduce_disk_budget(delta_supply: Quantity) {
        unimplemented!()
    }

    /// What taking `bytes` billed bytes of disk from the market costs the
    /// SENDER now, in all: the curve's price, the network surge fee and
    /// the sender's own surge fee (gofractally/psibase#2445). It is what
    /// `buy_disk(bytes)` charges, and what a transaction of the sender's
    /// whose root action stores `bytes` more than it removes is charged
    /// when the sender has no reserved disk, at an unchanged curve. A
    /// row's billed bytes are [`crate::storage_cost`], not its
    /// key and value. The split is in the query `diskQuote`.
    #[action]
    fn get_disk_cost(bytes: u64) -> Quantity {
        unimplemented!()
    }

    /// What giving back `bytes` of the SENDER's reserved disk
    /// (`sell_disk(bytes)`) pays now: the lesser of their share of the
    /// reservation's cost basis less the give-back fee, and what the curve
    /// releases for them. Nothing for bytes the sender has not reserved.
    #[action]
    fn disk_ref_quote(bytes: u64) -> Quantity {
        unimplemented!()
    }

    /// The three numbers of the curve a stored row is counted by, to
    /// show: informative ([`StorageCost`]). What a row costs is
    /// [`crate::storage_cost`].
    #[action]
    fn get_storage_cost() -> StorageCost {
        unimplemented!()
    }

    /// RESERVE: the sender buys `bytes` of disk from the market and holds
    /// them unused. Its reservation grows by `bytes` and its cost basis by
    /// the curve's price; the sender's fuel pays that and the surge fee,
    /// which is in no cost basis and is never returned. Fails if the
    /// sender's fuel does not cover it.
    #[action]
    fn buy_disk(bytes: u64) {
        unimplemented!()
    }

    /// GIVE BACK: the sender returns `bytes` of its reserved disk to the
    /// market. Its fuel is credited the lesser of their share of the cost
    /// basis less the give-back fee and what the curve releases; the rest
    /// of what the curve releases is the fee receiver's.
    #[action]
    fn sell_disk(bytes: u64) {
        unimplemented!()
    }

    /// The disk `user` has reserved, what it stands for, and the account's
    /// own average of bytes taken from the market, decayed to now. Told to
    /// `user` alone.
    #[action]
    fn get_disk_account(user: AccountNumber) -> DiskAccount {
        unimplemented!()
    }

    /// The disk price index: the spot price of disk averaged over a
    /// trailing window, with the running sum it is taken from. For any
    /// service. Of the block the call runs in, whether or not a
    /// transaction has been billed in it.
    #[action]
    fn get_disk_index() -> DiskIndex {
        unimplemented!()
    }

    /// The parameters of disk reservations, the surge fee and the index.
    #[action]
    fn get_disk_params() -> DiskParams {
        unimplemented!()
    }

    /// Sets the parameters of disk reservations, the surge fee and the
    /// index, all at once. The service itself sends this.
    #[action]
    fn set_disk_params(params: DiskParams) {
        unimplemented!()
    }

    /// Called by the system to indicate that the specified user has consumed a
    /// given amount of network bandwidth.
    ///
    /// If billing is enabled, the user will be billed for the consumption of
    /// this resource.
    #[action]
    fn useNetSys(user: AccountNumber, amount_bytes: u64) {
        unimplemented!()
    }

    /// Called by the system to indicate that the specified user has consumed a
    /// given amount of CPU.
    ///
    /// `amount_ns` is the time the transaction's own run took. `proof_gas`
    /// is the gas the transaction STATES for the checks of its claims, in
    /// the units a run is counted in (`claim_gas::gas` of its header's
    /// `claimBudget` under the pair it is held to), whatever the checks
    /// used; 0 for a transaction with no claim. It is billed as processor
    /// time at the rate `cpu_proof_rate` sets, added to `amount_ns`
    /// (`claim_gas::billed_time`).
    ///
    /// If billing is enabled, the user will be billed for the consumption of
    /// this resource.
    #[action]
    fn useCpuSys(user: AccountNumber, amount_ns: u64, proof_gas: u64) {
        unimplemented!()
    }

    /// The settlement of a transaction, called by `transact` once, at its
    /// end (gofractally/psibase#2437, gofractally/psibase#2445).
    ///
    /// `storage` has one entry per ROOT ACTION of the transaction, in
    /// order: what that action and everything it called stored, as the
    /// node counted it between two readings `transact` took. Each entry's
    /// bytes are applied in order. Of the bytes removed, those up to the
    /// payer's bytes paid for are the payer's own and the rest go to the
    /// pool of freed bytes. The bytes added less the payer's own removed are then
    /// a USE of disk if above zero, first from the payer's reservation
    /// and then from the market (the curve's price and the surge fee), or
    /// a FREE into the payer's reservation if below, which pays no
    /// tokens. The payer's credit moves once, for the sum. The write-only
    /// bytes are recorded and not charged. `system` is what the system's
    /// own bookkeeping stored in the transaction: taken from the bytes
    /// left, charged to nobody. A transaction without a payer (the boot's)
    /// has all of it counted as bytes nobody paid for.
    #[action]
    fn finishTx(storage: Vec<StorageUsage>, system: StorageUsage) {
        unimplemented!()
    }

    /// What the system stored after a transaction was settled (a credit
    /// row settlement made, the block's event merkle tree), told by
    /// `transact` when there is a net: accounted on the capacity curve,
    /// charged to nobody.
    #[action]
    fn sysStored(storage: StorageUsage) {
        unimplemented!()
    }

    /// The fuel `user` has, and what waits in its fuel escrow to be taken
    /// into it: two figures. Told to `user` alone.
    #[action]
    fn get_resources(user: AccountNumber) -> Fuel {
        unimplemented!()
    }

    /// Whether the current block can hold another transaction
    #[action]
    fn can_push_tx() -> bool {
        unimplemented!()
    }

    /// A notification called before the start of a transaction that specifies the primary
    /// actor responsible for the transaction. Used for any pre-tx initialization.
    /// (The service brings its figures of a block up to the block being
    /// built here: nobody reports a block's start to it.)
    #[action]
    fn prestartTx(actor: AccountNumber) {
        unimplemented!()
    }

    /// This action specifies which account is primarily responsible for
    /// paying the bill for any consumed resources.
    ///
    /// A time limit for the execution of the current tx/query will be set based
    /// on the resources available for the specified account.
    #[action]
    fn setBillableAcc(account: AccountNumber) {
        unimplemented!()
    }

    /// The settings of billing events, in the billing token's smallest
    /// unit: what an account pays for each record of its billing in the
    /// history (`history_price`); and what is taken off the bandwidth and
    /// CPU charges of an account that is sent no billing event, in parts
    /// per million (`quiet_discount_ppm`). The service itself sends this.
    #[action]
    fn set_billing_params(history_price: Quantity, quiet_discount_ppm: u32) {
        unimplemented!()
    }

    /// The commission rate: the part of the fees a payer pays that is for
    /// the payer's inviter, in parts per million (100,000 until set). The
    /// service itself sends this.
    #[action]
    fn set_commission(rate_ppm: u32) {
        unimplemented!()
    }

    /// Records the inviter of a new account. From `invite` alone, and
    /// only for an account that has no inviter: it is set once. A tenth
    /// (the commission rate) of the fees `account` pays from then on is
    /// commission, paid each time `account`'s fuel is refilled: a tenth
    /// of it (the same rate) to the inviter's own inviter, if it has
    /// one, and the rest to `inviter`. Each share is paid half as fuel,
    /// into the receiver's fuel escrow, and half as billing tokens, into
    /// its balance where that lands and otherwise into
    /// [`super::commission_address`].
    #[action]
    fn set_inviter(account: AccountNumber, inviter: AccountNumber) {
        unimplemented!()
    }

    /// The inviter of `account`, if it has one. For anyone.
    #[action]
    fn get_inviter(account: AccountNumber) -> Option<AccountNumber> {
        unimplemented!()
    }

    /// The sender's choice of billing events: 0, a UI event for each
    /// transaction and nothing kept (the default); [`super::BILLING_HISTORY`],
    /// a history event as well, which the sender pays for; or
    /// [`super::BILLING_QUIET`], no event at all.
    #[action]
    fn set_billing_events(events: u8) {
        unimplemented!()
    }

    #[action]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        unimplemented!()
    }

    /// What one transaction cost `account`, kept for an account that asked
    /// for it ([`super::BILLING_HISTORY`]): the same figures as the UI
    /// event ([`super::Billed`]). `disk_moved` is 1 when the transaction
    /// wrote or removed any billed byte, or reserved, gave back or
    /// redeemed; `disk` says what
    /// ([`super::DiskRecord`]). Of one size.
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
    /// bytes). Of every such block while a transaction is billed in
    /// every block; where blocks pass without one, of the newest such
    /// block passed alone.
    ///
    /// * `cpu_price`, `net_price`: the price of one billable unit of CPU
    ///   time and of network, in the billing token's smallest unit;
    /// * `disk_used`: bytes stored, the unpaid ones among them;
    /// * `disk_reserved`: bytes accounts hold reserved and unused;
    /// * `disk_pool`: bytes in the pool of freed bytes;
    /// * `disk_unpaid`: bytes stored that nobody paid for;
    /// * `disk_capacity`: all there is. What is left is the capacity less
    ///   the used, the reserved and the pool's;
    /// * `spot_price`: the curve's price of the next byte;
    /// * `surge_fee`: the network surge fee on a byte taken from the
    ///   market, `spot_price * surge_ppm / 1000000`;
    /// * `disk_index`: the spot price averaged over the index window.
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

    /// A bar of the network's resources that has closed
    /// ([`super::Candle`]): one event for each resolution
    /// ([`super::CANDLE_INTERVALS`]), emitted when its bucket closes.
    #[event(history)]
    fn candle2h(candle: Candle) {}
    #[event(history)]
    fn candle8h(candle: Candle) {}
    #[event(history)]
    fn candle1d(candle: Candle) {}
    #[event(history)]
    fn candle4d(candle: Candle) {}
}

/// The three integers of the curve a stored row is counted by
/// (gofractally/psibase#2509; doc/consensus/storage-billing.md), as the
/// service's `get_storage_cost` and its query `storageCost` say them: with
/// `n = key + value`, a row is about `n + min(cap, base + n*n/divisor)`
/// bytes. They are fixed in the node's code and are not the chain's to
/// set.
///
/// THEY ARE INFORMATIVE: for a page to show. They do not define the
/// function (the rounding down, the last size the curve holds for and
/// what a sum beyond 64 bits does are not in them). Whoever computes
/// what a row costs calls [`crate::storage_cost`] (the query `rowCost`
/// for a page), and does not work it out from these.
///
/// Each root action of a transaction is settled for the NET of the billed
/// bytes its rows add and remove: add up [`crate::storage_cost`] of
/// every row it makes, take off that of every row it removes, and for a
/// row it replaces the difference of the two. A net increase uses disk
/// (the payer's reserved disk first, then the market: `diskQuote`); a net
/// decrease returns the bytes to the payer's reserved disk and pays no
/// tokens (gofractally/psibase#2445).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    SimpleObject,
    psio::GraphqlObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct StorageCost {
    /// What a row of no bytes is counted as.
    pub base: u32,
    /// What the square of a row's bytes is divided by.
    pub divisor: u32,
    /// The most a row is counted over its own bytes.
    pub cap: u32,
}

impl Default for StorageCost {
    /// The curve: there is no other.
    fn default() -> Self {
        StorageCost {
            base: crate::STORAGE_COST_BASE as u32,
            divisor: crate::STORAGE_COST_DIVISOR as u32,
            cap: crate::STORAGE_COST_CAP as u32,
        }
    }
}

/// What a root action's net of rows is billed: the bytes it uses
/// (positive) or frees (negative). Each row is `(key_len, value_len)`,
/// the key being the WHOLE stored key: with the prefix of the handle a
/// service writes through, which for a table of a service is the
/// service's account and the table's number.
pub fn net_storage_cost(added: &[(u64, u64)], removed: &[(u64, u64)]) -> i128 {
    let sum = |rows: &[(u64, u64)]| -> i128 {
        rows.iter()
            .map(|(key, value)| crate::storage_cost(*key, *value) as i128)
            .sum()
    };
    sum(added) - sum(removed)
}

/// The bytes a disk price is quoted for: every price of disk this service
/// tells (spot price, surge fee, index) is the billing token's smallest
/// unit per MB.
pub const DISK_PRICE_BYTES: u64 = 1_000_000;

/// The floor of the network surge multiplier: at it the surge fee is
/// nothing. The fee on bytes from the market is the curve's price times
/// `(multiplier - SURGE_FLOOR) / SURGE_FLOOR`.
pub const SURGE_FLOOR: u64 = 1_000_000;

/// An account's disk (gofractally/psibase#2445): what `get_disk_account`
/// answers.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    SimpleObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct DiskAccount {
    /// Billed bytes the account has paid for and not used.
    pub reserved: u64,
    /// BYTES PAID FOR: the net bytes of rows the account has itself paid
    /// for and that are still stored. A free credits the account's
    /// reservation up to this figure and no further.
    pub paid: u64,
    /// Bytes of the pool of freed bytes accrued to the account and not
    /// yet redeemed. They become reserved bytes, up to `paid`, at the
    /// start of the next transaction the account pays for.
    pub accrued: u64,
    /// The billing tokens the reservation stands for, in the token's
    /// smallest unit. A give-back pays a share of it, less the fee.
    pub cost_basis: u64,
    /// COST IN USE: the billing tokens the account's bytes paid for stand
    /// for: what its disk in use cost it (the curve's price, never a
    /// surge fee). A byte freed, or redeemed from the pool, returns to
    /// the reservation with its share of this: the account's own average
    /// cost, whatever the price has become.
    pub cost_in_use: u64,
    /// The account's own average of bytes it took from the market: the
    /// sum of what it took, each amount decayed by `1 - 1/window` a block
    /// since. Decayed to the block `last_block`.
    pub taken: u64,
    /// The block `taken` was last brought up to.
    pub last_block: u32,
}

/// The disk price index (gofractally/psibase#2445): what `get_disk_index`
/// answers. Prices are the billing token's smallest unit per MB.
///
/// `cumulative` is the sum, over every block since the service began, of
/// the spot price at the block's start, modulo 2^64. A service that wants
/// the average over a span of its own keeps the figure and the block at
/// the span's start and divides the (wrapping) difference by the blocks.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    SimpleObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct DiskIndex {
    /// The spot price averaged over the trailing window: over the last
    /// `window_blocks` blocks, or the last 15/16 of them and up (the sum
    /// is kept at 16 points of the window), or over the life of the chain
    /// while that is shorter.
    pub index: u64,
    /// The spot price now.
    pub spot: u64,
    /// The running sum, to the block `block`.
    pub cumulative: u64,
    /// The last block whose price is in `cumulative`.
    pub block: u32,
    /// The window, in blocks.
    pub window_blocks: u32,
}

/// The parameters of disk reservations, the surge fee and the index
/// (gofractally/psibase#2445). `set_disk_params` sets them, all at once;
/// the defaults are what `init` sets.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    SimpleObject,
    psio::GraphqlObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct DiskParams {
    /// The fee on giving reserved disk back, in parts per million of its
    /// share of the cost basis.
    pub give_back_fee_ppm: u32,
    /// The target rate: the bytes a block the network means to let be
    /// taken from the market, net of what is given back.
    pub surge_target_rate: u64,
    /// The blocks the network's rate is averaged over: 1 to 255.
    pub surge_blocks_avg: u32,
    /// The network surge falls while the average rate is under this, in
    /// parts per million of the target rate.
    pub surge_idle_ppm: u32,
    /// The network surge rises while the average rate is over this, in
    /// parts per million of the target rate.
    pub surge_congested_ppm: u32,
    /// The time in which the surge multiplier doubles at one target rate
    /// over the threshold, in seconds.
    pub surge_doubling_sec: u32,
    /// The time in which the surge multiplier halves while the rate is
    /// under the idle threshold, in seconds: at most 4,545.
    pub surge_halving_sec: u32,
    /// The window of an account's own average: what it took decays by
    /// `1 - 1/window` a block.
    pub acct_window_blocks: u32,
    /// The account allowance: the level of an account's own average, in
    /// bytes, up to which it pays no account surge.
    pub acct_allowance: u64,
    /// The account surge factor, in parts per million: at twice the
    /// allowance, a byte costs the account this share of the curve's
    /// price more. (Half by default: 500000.)
    pub acct_factor_ppm: u32,
    /// The window of the disk price index, in blocks.
    pub index_window_blocks: u32,
}

impl Default for DiskParams {
    fn default() -> Self {
        DiskParams {
            give_back_fee_ppm: 100_000,
            surge_target_rate: 32_768,
            surge_blocks_avg: 60,
            surge_idle_ppm: 500_000,
            surge_congested_ppm: 1_000_000,
            surge_doubling_sec: 14_400,
            surge_halving_sec: 3_600,
            acct_window_blocks: 3_600,
            acct_allowance: 1024 * 1024 * 1024,
            acct_factor_ppm: 500_000,
            index_window_blocks: 86_400,
        }
    }
}

#[test]
fn the_three_numbers_say_the_curve() {
    // The numbers the query tells are the function's own, and over the
    // sizes a row has they give what the node counts. (A test of the
    // numbers, not a second rule: nothing computes a cost from them.)
    let StorageCost { base, divisor, cap } = StorageCost::default();
    assert_eq!((base, divisor, cap), (12, 256, 136));
    for n in 0..4096u64 {
        let over = (u64::from(base) + n * n / u64::from(divisor)).min(u64::from(cap));
        assert_eq!(crate::storage_cost(n, 0), n + over, "{n}");
        assert_eq!(crate::storage_cost(0, n), n + over, "{n}");
    }
    // Removing one row and adding another of equal cost is no net.
    assert_eq!(net_storage_cost(&[(20, 40)], &[(30, 30)]), 0);
    // 420 bytes are 556; 120 bytes are 120 + 12 + 56 = 188.
    assert_eq!(net_storage_cost(&[(20, 400)], &[(30, 90)]), 556 - 188);
}

/// An account's choice of billing events (`set_billing_events`): a record
/// of each transaction's billing is kept in the history, and paid for. Off
/// unless the account turns it on.
pub const BILLING_HISTORY: u8 = 1;

/// An account's choice of billing events: none at all.
pub const BILLING_QUIET: u8 = 2;

/// The event bit of the billing UI event: the low 56 bits of the `type` of
/// the body a subscriber is sent (the kind, UI, is in the top 8).
pub const UI_EVENT_BILLED: u64 = 1;

/// The event bit of the per-block UI event ([`Summary`]).
pub const UI_EVENT_SUMMARY: u64 = 2;

/// What one transaction cost its payer and what it did to the payer's
/// disk: the data of the billing UI event, which this service emits to
/// the payer alone at the end of every transaction it is billed for
/// (gofractally/psibase#2408, gofractally/psibase#2445). It is stored
/// nowhere; a client that is listening keeps it. An account that asked
/// for it (`BILLING_HISTORY`) has the same figures kept in the history.
/// NOTHING ELSE IS EMITTED FOR DISK in a transaction.
///
/// On the wire: 201 bytes, the fields in this order, little-endian.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Billed {
    pub account: crate::AccountNumber,
    /// Charged to one of the account's named reserves, and `credit` is
    /// that reserve's.
    pub reserve: bool,
    /// The transaction's size.
    pub net_bytes: u64,
    /// The time it ran.
    pub cpu_ns: u64,
    /// The net of the objective state it stored, in billed bytes
    /// (gofractally/psibase#2437): `disk_added - disk_removed`.
    pub disk_bytes: i64,
    /// What each of the three cost, in the billing token's smallest unit;
    /// for disk, what bytes taken from the market cost (the curve's price
    /// and the surge fee) less what giving reserved bytes back paid:
    /// negative when the transaction was paid more than it was charged.
    pub net_cost: u64,
    pub cpu_cost: u64,
    pub disk_cost: i64,
    /// What it cost in all: the three, the price of a record in the
    /// history where the account has one kept, less any discount.
    /// Negative when more was paid for disk given back than was charged.
    pub cost: i64,
    /// The fuel that remains. What waits in the fuel escrow is not in
    /// it.
    pub credit: u64,
    /// The billed bytes its writes added to objective state, and those
    /// they removed, as the node counted them.
    pub disk_added: u64,
    pub disk_removed: u64,
    /// The billed bytes it wrote to the write-only database (events).
    /// Recorded; not charged.
    pub write_only_bytes: u64,
    /// WHAT THE TRANSACTION DID TO THE ACCOUNT'S DISK, in billed bytes
    /// (gofractally/psibase#2445). Used from its reserved disk, at no
    /// cost:
    pub disk_from_reserve: u64,
    /// used beyond that, bought from the market;
    pub disk_from_market: u64,
    /// reserved (`buy_disk`), bought from the market;
    pub disk_bought: u64,
    /// given back to the market (`sell_disk`);
    pub disk_sold: u64,
    /// freed into its reserved disk (bytes it had paid for);
    pub disk_freed: u64,
    /// removed beyond what it had paid for: gone to the pool of freed
    /// bytes;
    pub disk_pooled: u64,
    /// and made its reserved disk from the pool, at the transaction's
    /// start.
    pub disk_redeemed: u64,
    /// What the bytes from the market (`disk_from_market` and
    /// `disk_bought`) cost: the curve's price,
    pub disk_curve: u64,
    /// and the surge fee. (What a give-back paid is these two less
    /// `disk_cost`.)
    pub disk_surge: u64,
    /// THE ACCOUNT'S DISK AFTER the transaction: bytes reserved, bytes
    /// paid for, the cost basis of the reservation and the cost in use.
    pub reserved: u64,
    pub paid: u64,
    pub cost_basis: u64,
    pub cost_in_use: u64,
}

impl Billed {
    pub const SIZE: usize = 201;

    pub fn pack(&self) -> [u8; Self::SIZE] {
        let mut out = [0u8; Self::SIZE];
        out[0..8].copy_from_slice(&self.account.value.to_le_bytes());
        out[8] = self.reserve as u8;
        let figures: [u64; 24] = [
            self.net_bytes,
            self.cpu_ns,
            self.disk_bytes as u64,
            self.net_cost,
            self.cpu_cost,
            self.disk_cost as u64,
            self.cost as u64,
            self.credit,
            self.disk_added,
            self.disk_removed,
            self.write_only_bytes,
            self.disk_from_reserve,
            self.disk_from_market,
            self.disk_bought,
            self.disk_sold,
            self.disk_freed,
            self.disk_pooled,
            self.disk_redeemed,
            self.disk_curve,
            self.disk_surge,
            self.reserved,
            self.paid,
            self.cost_basis,
            self.cost_in_use,
        ];
        for (i, figure) in figures.iter().enumerate() {
            out[9 + 8 * i..17 + 8 * i].copy_from_slice(&figure.to_le_bytes());
        }
        out
    }

    pub fn unpack(data: &[u8]) -> Option<Self> {
        if data.len() != Self::SIZE || data[8] > 1 {
            return None;
        }
        let u = |at: usize| u64::from_le_bytes(data[at..at + 8].try_into().unwrap());
        let f = |i: usize| u(9 + 8 * i);
        Some(Billed {
            account: crate::AccountNumber::new(u(0)),
            reserve: data[8] == 1,
            net_bytes: f(0),
            cpu_ns: f(1),
            disk_bytes: f(2) as i64,
            net_cost: f(3),
            cpu_cost: f(4),
            disk_cost: f(5) as i64,
            cost: f(6) as i64,
            credit: f(7),
            disk_added: f(8),
            disk_removed: f(9),
            write_only_bytes: f(10),
            disk_from_reserve: f(11),
            disk_from_market: f(12),
            disk_bought: f(13),
            disk_sold: f(14),
            disk_freed: f(15),
            disk_pooled: f(16),
            disk_redeemed: f(17),
            disk_curve: f(18),
            disk_surge: f(19),
            reserved: f(20),
            paid: f(21),
            cost_basis: f(22),
            cost_in_use: f(23),
        })
    }
}

// The client plugin reads these bytes with code of its own
// (packages/system/VirtualServer/client-plugin, `billed`), whose test has
// the same ones: the two change together.
#[test]
fn a_billing_event_is_these_bytes() {
    let event = Billed {
        account: crate::AccountNumber::new(0x09178f0000000000),
        reserve: true,
        net_bytes: 113,
        cpu_ns: 1_500_000,
        disk_bytes: -92,
        net_cost: 226,
        cpu_cost: 15,
        disk_cost: -248,
        cost: -7,
        credit: 1,
        disk_added: 256,
        disk_removed: 348,
        write_only_bytes: 300,
        disk_from_reserve: 100,
        disk_from_market: 156,
        disk_bought: 4096,
        disk_sold: 512,
        disk_freed: 92,
        disk_pooled: 7,
        disk_redeemed: 64,
        disk_curve: 1234,
        disk_surge: 56,
        reserved: 5000,
        paid: 6000,
        cost_basis: 70000,
        cost_in_use: 80000,
    };
    let data = event.pack();
    let hex: String = data.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(
        hex,
"00000000008f170901710000000000000060e3160000000000a4ffffffffffffffe2000000000000000f0000000000000008fffffffffffffff9ffffffffffffff010000000000000000010000000000005c010000000000002c0100000000000064000000000000009c00000000000000001000000000000000020000000000005c0000000000000007000000000000004000000000000000d20400000000000038000000000000008813000000000000701700000000000070110100000000008038010000000000"
    );
    assert_eq!(Billed::unpack(&data), Some(event));
    for cut in 0..data.len() {
        assert_eq!(Billed::unpack(&data[..cut]), None);
    }
}

/// THE NETWORK'S RESOURCES NOW: the data of the UI event this service
/// emits to everybody once in a block a transaction is billed in, with
/// the figures of the block's start
/// (gofractally/psibase#2445). It is stored nowhere and nothing on chain
/// depends on it: a page that is open follows the figures from it without
/// asking again. Disk figures are billed bytes; prices of disk are the
/// billing token's smallest unit per MB ([`DISK_PRICE_BYTES`]); `cpu_price`
/// and `net_price` are the price of one billable unit.
///
/// On the wire: 96 bytes, the fields in this order, little-endian.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    pub block_num: u32,
    /// The block's time, in seconds since 1970.
    pub time_sec: u32,
    pub spot_price: u64,
    pub surge_fee: u64,
    pub surge_ppm: u64,
    pub disk_used: u64,
    pub disk_reserved: u64,
    pub disk_pool: u64,
    pub disk_unpaid: u64,
    pub disk_capacity: u64,
    pub disk_index: u64,
    pub cpu_price: u64,
    pub net_price: u64,
}

impl Summary {
    pub const SIZE: usize = 96;

    fn figures(&self) -> [u64; 11] {
        [
            self.spot_price,
            self.surge_fee,
            self.surge_ppm,
            self.disk_used,
            self.disk_reserved,
            self.disk_pool,
            self.disk_unpaid,
            self.disk_capacity,
            self.disk_index,
            self.cpu_price,
            self.net_price,
        ]
    }

    pub fn pack(&self) -> [u8; Self::SIZE] {
        let mut out = [0u8; Self::SIZE];
        out[0..4].copy_from_slice(&self.block_num.to_le_bytes());
        out[4..8].copy_from_slice(&self.time_sec.to_le_bytes());
        for (i, figure) in self.figures().iter().enumerate() {
            out[8 + 8 * i..16 + 8 * i].copy_from_slice(&figure.to_le_bytes());
        }
        out
    }

    pub fn unpack(data: &[u8]) -> Option<Self> {
        if data.len() != Self::SIZE {
            return None;
        }
        let f = |i: usize| u64::from_le_bytes(data[8 + 8 * i..16 + 8 * i].try_into().unwrap());
        Some(Summary {
            block_num: u32::from_le_bytes(data[0..4].try_into().unwrap()),
            time_sec: u32::from_le_bytes(data[4..8].try_into().unwrap()),
            spot_price: f(0),
            surge_fee: f(1),
            surge_ppm: f(2),
            disk_used: f(3),
            disk_reserved: f(4),
            disk_pool: f(5),
            disk_unpaid: f(6),
            disk_capacity: f(7),
            disk_index: f(8),
            cpu_price: f(9),
            net_price: f(10),
        })
    }
}

#[test]
fn a_summary_event_is_these_bytes() {
    let event = Summary {
        block_num: 1234,
        time_sec: 1765152000,
        spot_price: 1250000,
        surge_fee: 125,
        surge_ppm: 100,
        disk_used: 7000000,
        disk_reserved: 4096,
        disk_pool: 512,
        disk_unpaid: 6000000,
        disk_capacity: 499000000000,
        disk_index: 1249000,
        cpu_price: 3,
        net_price: 2,
    };
    let data = event.pack();
    let hex: String = data.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(
        hex,
"d204000000153669d0121300000000007d000000000000006400000000000000c0cf6a000000000000100000000000000002000000000000808d5b000000000000beb72e74000000e80e13000000000003000000000000000200000000000000"
    );
    assert_eq!(Summary::unpack(&data), Some(event));
    assert_eq!(Summary::unpack(&data[..95]), None);
}

/// What a transaction did to its payer's disk, the account's disk after
/// it, and when: the `disk` of the history event `billed`. The figures are
/// those of [`Billed`] (`disk_from_reserve` and the rest), without the
/// prefix.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    SimpleObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct DiskRecord {
    pub from_reserve: u64,
    pub from_market: u64,
    pub bought: u64,
    pub sold: u64,
    pub freed: u64,
    pub pooled: u64,
    pub redeemed: u64,
    pub curve: u64,
    pub surge: u64,
    pub reserved: u64,
    pub paid: u64,
    pub cost_basis: u64,
    pub cost_in_use: u64,
    /// The block the transaction was in, and that block's time in seconds
    /// since 1970.
    pub block_num: u32,
    pub time_sec: u32,
}

/// What `get_resources` answers: the account's fuel, and what waits in its
/// fuel escrow in the token service to be taken into it, in the billing
/// token's smallest unit.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    SimpleObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Fuel {
    /// The number billing lowers: what the account's transactions are
    /// charged to.
    pub fuel: u64,
    /// Paid for and not yet counted: taken whole into `fuel` at the next
    /// refill.
    pub escrow: u64,
}

/// The resolutions of the bars of the network's resources, in seconds: 2
/// hours, 8 hours, a day and 4 days, so that a week, a month, a quarter
/// and a year are each under 100 bars (84, 90, 90 and 92).
pub const CANDLE_INTERVALS: [u32; 4] = [7_200, 28_800, 86_400, 345_600];

/// The most bars one read answers.
pub const CANDLE_MOST: u32 = 100;

/// One bar of the network's resources (gofractally/psibase#2445): prices
/// at the bucket's open, high, low and close, taken once in a block a
/// transaction is billed in, and how disk was allocated at its close. Prices of disk are the billing token's
/// smallest unit per MB; `cpu_*` and `net_*` are the price of one billable
/// unit. The bar that is open is a row of the service; a bar that has
/// closed is a history event (`candle2h`, `candle8h`, `candle1d`,
/// `candle4d`).
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    SimpleObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Candle {
    /// The length of the bucket, in seconds.
    pub interval: u32,
    /// The second the bucket starts at: a multiple of `interval`.
    pub bucket: u32,
    pub spot_open: u64,
    pub spot_high: u64,
    pub spot_low: u64,
    pub spot_close: u64,
    pub surge_open: u64,
    pub surge_high: u64,
    pub surge_low: u64,
    pub surge_close: u64,
    pub cpu_open: u64,
    pub cpu_high: u64,
    pub cpu_low: u64,
    pub cpu_close: u64,
    pub net_open: u64,
    pub net_high: u64,
    pub net_low: u64,
    pub net_close: u64,
    /// At the close: bytes stored (the unpaid ones among them), bytes
    /// accounts hold reserved, bytes in the pool, bytes stored that
    /// nobody paid for, all there is, and the disk price index.
    pub disk_used: u64,
    pub disk_reserved: u64,
    pub disk_pool: u64,
    pub disk_unpaid: u64,
    pub disk_capacity: u64,
    pub disk_index: u64,
}

/// The escrow kind, of this service's own, of an account's fuel
/// (`vserver.<account>.<KIND_FUEL>`): what the account has prepaid for
/// resources. The token service knows nothing of fuel: this is a kind in
/// this service's own range like any other trustee's.
pub const KIND_FUEL: crate::services::tokens::Kind = crate::services::tokens::Kind::own(15);

/// The escrow kind, of this service's own, of a named reserve of fuel
/// (`vserver.<owner>.<KIND_RESERVE>.<tag>`). Unlike an account's main fuel
/// ([`KIND_FUEL`]), a reserve is not kept when it is empty: there is one
/// per credential, and an emptied one leaves no row behind.
pub const KIND_RESERVE: crate::services::tokens::Kind = crate::services::tokens::Kind::own(16);

/// The escrow type, of this service's own, in which it holds the fees it has
/// collected for the fee receiver (`vserver.<fee_receiver>.<KIND_FEES>`). The
/// receiver withdraws from it to its own balance when it likes.
pub const KIND_FEES: crate::services::tokens::Kind = crate::services::tokens::Kind::own(17);

/// The escrow type, of this service's own, in which it holds the half of
/// an inviter's commission that is paid in tokens the inviter can spend,
/// where the inviter's balance would not take the payment at once
/// (`vserver.<inviter>.<KIND_COMMISSION>`). Only this service pays in; the
/// inviter withdraws, any part, when it likes.
pub const KIND_COMMISSION: crate::services::tokens::Kind = crate::services::tokens::Kind::own(18);

/// The tag of the named reserve `sub_account`: the first 8 bytes of the
/// sha-256 of the name, as a little-endian number; 1 where that is 0 (the
/// token service reads 0 as "no tag").
///
/// A reserve is one of ONE ACCOUNT'S, so two names need differ only among
/// that account's own reserves, and only the account (or a service it
/// lets act for it) names them. Two of an account's names give one tag
/// with odds of 1 in 2^64 for a pair: among a million reserves of one
/// account, about 3 in 100 million that any two meet. Two names that did
/// meet would be one reserve of that account, and nobody else's.
pub fn res_sub_tag(sub_account: &str) -> crate::services::tokens::Tag {
    let hash = crate::sha256(sub_account.as_bytes());
    let mut first = [0u8; 8];
    first.copy_from_slice(&hash[..8]);
    crate::services::tokens::Tag(u64::from_le_bytes(first).max(1))
}

/// Where an account's fuel is: `vserver.<account>.fuel`, or its named
/// reserve `vserver.<account>.<KIND_RESERVE>.<tag>`. Buying fuel, for oneself
/// or for anyone else, is a `tokens` transfer to this address in the token
/// `get_billing_token` names.
pub fn fuel_address(
    account: crate::AccountNumber,
    sub_account: Option<&str>,
) -> crate::services::tokens::Address {
    match sub_account {
        None => crate::services::tokens::Address::held(SERVICE, account, KIND_FUEL),
        Some(name) => crate::services::tokens::Address {
            trustee: SERVICE,
            beneficiary: account,
            kind: KIND_RESERVE,
            tag: res_sub_tag(name),
        },
    }
}

/// Where the fees collected for `fee_receiver` are held until it withdraws
/// them: a `tokens` transfer by the receiver from this address to its own
/// balance, of any part.
pub fn fees_address(fee_receiver: crate::AccountNumber) -> crate::services::tokens::Address {
    crate::services::tokens::Address::held(SERVICE, fee_receiver, KIND_FEES)
}

/// Where the spendable half of the commission of `inviter` is held when
/// its balance would not take it at once: the inviter withdraws with a
/// `tokens` transfer from this address to its own balance, of any part.
pub fn commission_address(inviter: crate::AccountNumber) -> crate::services::tokens::Address {
    crate::services::tokens::Address::held(SERVICE, inviter, KIND_COMMISSION)
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}

#[cfg(test)]
mod reserve_tag_tests {
    use super::*;
    use crate::services::tokens::Tag;

    #[test]
    fn a_reserves_tag_is_made_from_its_name_and_no_two_of_these_names_share_one() {
        // The same name, the same tag; never "no tag".
        assert_eq!(res_sub_tag("games"), res_sub_tag("games"));
        assert!(!res_sub_tag("games").is_none() && !res_sub_tag("").is_none());
        // The first 8 bytes of the name's sha-256, little-endian.
        let hash = crate::sha256(b"games");
        let first: [u8; 8] = hash[..8].try_into().unwrap();
        assert_eq!(res_sub_tag("games"), Tag(u64::from_le_bytes(first)));
        // The names in use: a credential's number in decimal digits (the
        // credentials service names one reserve for each), and words.
        let mut seen = std::collections::BTreeSet::new();
        for id in 0..100_000u32 {
            assert!(seen.insert(res_sub_tag(&id.to_string())), "{id}");
        }
        for name in ["games", "other", "Games", "games ", "g", "savings", "rent"] {
            assert!(seen.insert(res_sub_tag(name)), "{name}");
        }
        // The address: this service holds it for the account, under the
        // reserve's kind and that tag; the main fuel has no tag.
        let alice: crate::AccountNumber = "alice".parse().unwrap();
        let games = fuel_address(alice, Some("games"));
        assert_eq!(
            (games.trustee, games.beneficiary, games.kind, games.tag),
            (SERVICE, alice, KIND_RESERVE, res_sub_tag("games"))
        );
        assert_eq!(fuel_address(alice, None).tag, Tag::NONE);
        assert_ne!(games, fuel_address(alice, Some("other")));
    }
}
