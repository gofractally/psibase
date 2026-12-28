//! The interface of a billing service
//!
//! `transact` is told which service bills (`setBillingService`), and
//! calls that account by this interface, whatever account it is. No
//! account is named here: a service is a billing service by declaring
//! these actions with these arguments, and by being named in
//! `transact`'s row.
//!
//! | Action | Called by |
//! |---|---|
//! | `startBilling(facts)` | `transact`, inside `setBillingService` |
//! | `startTransaction(start) -> TransactionLimits` | `transact`, once for a transaction, before the first authority is checked |
//! | `endTransaction(usage)` | `transact`, once for a transaction, at its end |
//! | `settlementStored(stored)` | `transact`, after `endTransaction`, only when something was stored net since the reading `endTransaction` was told |
//! | `canPushTransaction(block) -> bool` | the queue service, outside consensus |
//!
//! There is no action for a block's start. The one call back a billing
//! service makes is `transact::setTransactionLimits`.
//!
//! # What a billing service is called with
//!
//! The sender of each call is the account `transact`, except the last. A
//! call that aborts fails the transaction it is made in, and so does an
//! answer of `startTransaction` that cannot be read.
//!
//! 1. `startBilling(facts)`. THE START ACTION, the first call a service
//!    gets: made once, from inside `transact::setBillingService(account)`,
//!    in the same action, after the row that names the service is
//!    written, with the block it is started in. See "The start action"
//!    below.
//! 2. `startTransaction(start) -> TransactionLimits`. Before the
//!    authority of the first action is checked, and before any code an
//!    account chose has run: who pays, the size of the packed
//!    transaction, the gas it states for the checks of its claims, and
//!    the block. It runs under `transact`'s default run limit. THE ANSWER
//!    IS APPLIED AT ONCE: a `runNs` it names is the run limit of the
//!    transaction from there on, in the place of the default; none
//!    leaves the default. The shortest answer is one byte, `00`.
//! 3. `endTransaction(usage)`. THE SETTLEMENT, once at the end of a
//!    transaction, after its last action and the callbacks: the time the
//!    run took, what each root action stored, in order, what the system
//!    stored on its own account, and the services that ran (that list
//!    is handed empty today: `transact` does not ask the node yet). In a
//!    transaction of several actions that names the service,
//!    `storedByAction` has an entry for the root action that named it
//!    and for each one after it, and `cpuNs` is 0: the clock is read,
//!    and the run billed, only where the service the transaction is
//!    ended with is the one it was started with.
//! 4. `settlementStored(stored)`. After the end: what was stored since
//!    the reading the end was told, only where it is not zero net.
//! 5. `canPushTransaction(block) -> bool`. Asked by the queue service
//!    (`r-transact`, which is the sender) before it offers a transaction
//!    to a block, with the block it is filling: whether the block has
//!    room for another. NOT ASKED for the one transaction that names the
//!    billing service (the next section).
//!
//! 2 is made for a transaction whose authority is checked: not for the
//! transactions of a chain's first block. 3 and 4 are made for every
//! transaction applied while the service is named, those too. None of 2
//! to 4 is made in the two transactions of the next section.
//!
//! WHAT A BILLING SERVICE STORES IN A CALL OF THE INTERFACE IS THE
//! SYSTEM'S OWN: no account is charged for it. 2 is made before a
//! transaction's first action runs: `transact` takes what the service
//! stored in it out of what that action is told to have stored, and
//! tells it in `systemStored` of 3. What it stores in 3 is told in 4.
//! What it stores in 4, and in 1, is told to nobody: a service knows its
//! own rows. (So a service may bring its figures up to the block being
//! built in the first call a block makes of it, which is 2, and its rows
//! are nobody's charge.) WHAT IT STORES WHILE THE TRANSACTION'S ACTIONS
//! RUN (called by an action, or by the check of an authority) IS IN THAT
//! ROOT ACTION'S FIGURE: `transact` marks nothing as the system's there.
//! A service that wants such bytes charged to nobody counts them itself
//! and takes them off the figure.
//!
//! WHAT IS STORED AFTER THE LAST READING A SERVICE WAS TOLD IS KEPT FOR
//! THE NEXT END. `transact` saves the root of the event tree last, after
//! 3 and 4, so that an event of the proven kind a billing service emits
//! while it settles is under the root. What that save stored, what 4
//! itself stored, and what blocks' starts stored (the next section) wait
//! in one row of `transact`'s, added and removed, and are in
//! `systemStored` of the next 3.
//!
//! # Two transactions call no billing service
//!
//! A call that aborts fails the transaction it is made in, and a billing
//! service is a network's own code. So that one that ABORTS IN ITS CALLS,
//! OR HAS NO CODE, can stop neither every block nor its own removal
//! (gofractally/psibase#3478), two transactions make none of the calls 2
//! to 4. Each is known by its form alone. (A service that DOES NOT RETURN
//! from a call is not held by this: the run in which the queue asks it
//! (5) has no time limit in either node program, and a limit a billing
//! service sets has no upper bound. gofractally/psibase#3507.)
//!
//! - THE NODE'S OWN TRANSACTION AT A BLOCK'S START. A billing service is
//!   not told that a block starts. It learns the block's number and time
//!   from the first call it gets in a block (2 carries them, and so does
//!   5), and does there what it does once a block, for the blocks that
//!   passed without a call too. WHAT THAT TRANSACTION STORED IS NOT
//!   LOST: it is kept and handed on in `systemStored` of the next 3.
//!   (Most starts store nothing net. One stores where it is a chain's
//!   first, where it schedules a snapshot, and where the event indexer
//!   stores at its own start.) What it added to the write-only database
//!   is told to nobody.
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
//!   no end. The same action from another sender, an action of that name
//!   on another service, or the action beside another one, is an
//!   ordinary transaction with all its calls.
//!   THE WAY OUT ON A BOOTED CHAIN IS THIS ONE TRANSACTION, SIGNED BY
//!   ENOUGH PRODUCERS: there `transact` answers to `root`, and `root` to
//!   the producers' strong threshold, so it carries the claims of that
//!   many producers' own accounts. A PROPOSAL IS NOT A WAY OUT: a
//!   proposal's own transactions are billed, and are stopped by the
//!   service they mean to remove.
//!   THE QUEUE SERVICE OFFERS IT TO A BLOCK FIRST AND ASKS NOBODY: once
//!   it has passed the checks of a push (its signatures and its trial
//!   run among them) it waits in a table of the queue's own, which the
//!   queue reads before it asks `canPushTransaction` (5). A service that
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
//!   RETURNED, and tells (`endTransaction`, `settlementStored`) of what
//!   is stored after that reading only. So the count must hold every
//!   byte that is stored when the action returns: what was there before,
//!   the row that names the service, and the rows the service writes in
//!   the action itself. Nothing is told twice and nothing falls between,
//!   in however many transactions an installer sends its list.
//!
//! # What a billing service may send
//!
//! - `transact::setTransactionLimits(limits) -> TransactionLimits`: THE
//!   ONE CALL BACK. Other limits for the transaction being run, in the
//!   place of those the service answered 2 with; an absent `runNs` is
//!   `transact`'s default again (`transact::getRunLimit`: 200 ms until
//!   `transact` sets another; gofractally/psibase#3471). The limit set
//!   last holds, longer or shorter. Taken from the service the
//!   transaction was STARTED WITH and from nobody else, and only between
//!   the return of 2 and the call of 3: not from inside either call, not
//!   in a transaction the service was not started in (a boot's, the one
//!   that names it), and not after an action of the transaction named
//!   another service or none.
//! - `transact::getBillingService() -> AccountNumber`: anybody may ask.
//!   The null account where none is named.
//!
//! # How a record of these calls grows
//!
//! Every action takes ONE argument, a record, and the records grow by the
//! rule of the format and by no other. The rule, as the specification has
//! it (`external/psio/docs/pssz-spec.md`, section 3.1):
//!
//! > **Evolution and width.** W is fixed for the lifetime of a type. An
//! > optional field may be appended (§7) only if it does not change W. A
//! > type without an explicit cap therefore has only the slack between its
//! > inferred bound and the top of its width class (255, 65 535). A type
//! > that needs room for future optional fields must declare an explicit
//! > cap large enough to cover them from the start.
//!
//! and, of what may change (section 7.5) and what may not (section 7.6):
//!
//! > ✓ Append a new **optional** field at the end.
//!
//! > ✓ **Widen** a length bound — raise a `max`, lower or drop a `min`,
//! > replace `exact N` by a range that contains N, drop the bound — at the
//! > member or at any position below it (§3.5), provided no offset width
//! > changes anywhere (the member's own list / map / tuple, and the
//! > record).
//!
//! > ✗ **Tighten** a length bound — lower a `max`, raise or add a `min`,
//! > add a bound where there was none, turn a range into `exact N` — at
//! > any depth.
//!
//! > ✗ Lower a record's `max-dynamic-data`, or move it to another width
//! > class.
//!
//! So a record here gains a member in one way: an optional member at its
//! end, which the other side may ignore. An older reader drops a member
//! it does not know and a newer one reads a member an older writer left
//! out as absent. A change the other side MUST understand is not growth:
//! it is a new action under a new name.
//!
//! THE CAPS ARE STATED FROM THE FIRST SHAPE. Five of the six records hold
//! a few members of fixed size and declare `max-dynamic-data: 253`
//! ([`RECORD_CAP`]). Why 253 and not 255: an action's argument list is the
//! tuple of its one argument, whose bound is the record's cap and 2 more,
//! so with 253 the list is 1 byte wide like the record, and with 254 or
//! 255 it would be 2 bytes wide. The specification would let such a cap
//! rise to 255; THESE DO NOT MOVE, because the list that holds the record
//! would change its width with them. [`TransactionUsage`] holds a list
//! with no bound (what each root action stored), so it is 4 bytes wide
//! from the first day, declares no cap, and takes any appended optional;
//! its list of called services states its own bound,
//! [`MAX_CALLED_SERVICES`].
//!
//! Each record's first shape is kept below as a frozen type
//! ([`first_shapes`]), and the build fails unless the record of today is a
//! later form of it by the format's own check, and unless each record and
//! each argument list has the width of the first day.
//! `doc/consensus/vectors/billing-interface.json` holds the bytes of one
//! value of each, which both languages read.
#![allow(non_snake_case)]

use crate::{AccountNumber, BlockNum, BlockTime, StorageUsage};

/// The cap of a record of this interface that holds members of fixed size
/// only (`max-dynamic-data`). It never moves: see the head of this file.
pub const RECORD_CAP: usize = 253;

/// The most services an end record names: the most the node tells
/// (`getCalledServices`: no limit of the count is above 64,
/// doc/consensus/service-count.md, "What a privileged service is told").
pub const MAX_CALLED_SERVICES: usize = 64;

/// The argument of `startBilling`: the block a billing service is started
/// in.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[pssz(max_dynamic_data = 253)]
pub struct BillingInit {
    /// The block's number
    pub blockNum: BlockNum,
    /// The block's time
    pub blockTime: BlockTime,
}

/// The argument of `startTransaction`.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[pssz(max_dynamic_data = 253)]
pub struct TransactionStart {
    /// Who pays, unless the billing service itself knows better: the
    /// sender of the transaction's first action
    pub payer: AccountNumber,
    /// Who acts: the sender of the transaction's first action. (The same
    /// account as `payer` today. Both are here because a member every
    /// billing service must be able to rely on cannot be added later.)
    pub actor: AccountNumber,
    /// The length of the packed transaction in bytes; its proofs are not
    /// in it
    pub netBytes: u32,
    /// The gas the transaction states for the checks of its claims, in
    /// the units a run is counted in; 0 with no claim
    pub claimGas: u64,
    /// The block this run is in. A billing service is told of no block's
    /// start: this is how it learns that a block has begun.
    pub blockNum: BlockNum,
    /// That block's time
    pub blockTime: BlockTime,
}

/// The answer of `startTransaction`, and the argument and the answer of
/// `transact::setTransactionLimits`. A member means the same in each
/// place: absent is `transact`'s default.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[pssz(max_dynamic_data = 253)]
pub struct TransactionLimits {
    /// The longest this transaction may run where a block is produced, in
    /// nanoseconds from the start of its run; absent: `transact`'s
    /// default run limit
    pub runNs: Option<u64>,
}

/// The argument of `endTransaction`.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct TransactionUsage {
    /// The time of the run up to the reading, in nanoseconds; 0 where
    /// this service was not called `startTransaction` in the transaction
    /// (the clock is then not read)
    pub cpuNs: u64,
    /// What the system's own bookkeeping stored in this transaction, up
    /// to the reading taken before this call, and what was stored where
    /// no billing service was told since a transaction was last ended:
    /// by blocks' starts, and after the last reading of an earlier
    /// transaction (the save of the event tree's root, which is the last
    /// thing of a transaction)
    pub systemStored: StorageUsage,
    /// What each root action stored, in order
    pub storedByAction: Vec<StorageUsage>,
    /// The services that ran in the transaction up to this call, each
    /// once, the lowest number first: the node's own count
    /// (`getCalledServices`), which is the same on every node. `transact`
    /// and the billing service are among them like any other, where they
    /// ran. At most [`MAX_CALLED_SERVICES`]. (HANDED EMPTY TODAY:
    /// `transact` does not ask the node yet. The member is here from the
    /// first shape so that asking changes no record.)
    #[psio(max = 64)]
    pub calledServices: Vec<AccountNumber>,
}

/// The argument of `settlementStored`.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[pssz(max_dynamic_data = 253)]
pub struct SettlementStored {
    /// What was stored between the reading handed in `endTransaction` and
    /// the reading taken when that call returned
    pub stored: StorageUsage,
}

/// The argument of `canPushTransaction`: the block the queue is asked
/// for. (A billing service's rows may be of an earlier block when it is
/// asked.)
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[pssz(max_dynamic_data = 253)]
pub struct QueueQuestion {
    /// The number of the block being produced
    pub blockNum: BlockNum,
    /// That block's time
    pub blockTime: BlockTime,
}

/// THE FIRST SHAPE OF EACH RECORD, frozen. Nothing here ever changes: a
/// record above is held to be a later form of its first shape, by the
/// format's own check, where this file is compiled.
pub mod first_shapes {
    use crate::{AccountNumber, BlockNum, BlockTime, StorageUsage};

    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
    #[pssz(max_dynamic_data = 253)]
    pub struct BillingInit {
        pub blockNum: BlockNum,
        pub blockTime: BlockTime,
    }

    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
    #[pssz(max_dynamic_data = 253)]
    pub struct TransactionStart {
        pub payer: AccountNumber,
        pub actor: AccountNumber,
        pub netBytes: u32,
        pub claimGas: u64,
        pub blockNum: BlockNum,
        pub blockTime: BlockTime,
    }

    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
    #[pssz(max_dynamic_data = 253)]
    pub struct TransactionLimits {
        pub runNs: Option<u64>,
    }

    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
    pub struct TransactionUsage {
        pub cpuNs: u64,
        pub systemStored: StorageUsage,
        pub storedByAction: Vec<StorageUsage>,
        #[psio(max = 64)]
        pub calledServices: Vec<AccountNumber>,
    }

    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
    #[pssz(max_dynamic_data = 253)]
    pub struct SettlementStored {
        pub stored: StorageUsage,
    }

    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
    #[pssz(max_dynamic_data = 253)]
    pub struct QueueQuestion {
        pub blockNum: BlockNum,
        pub blockTime: BlockTime,
    }
}

// THE BUILD FAILS unless each record is a later form of its first shape
// and has the width of the first day, and unless each action's argument
// list has: 1 byte everywhere but at the end record, which is 4 wide
// because it holds a list with no bound.
const _: () = {
    use psio::pssz::{auto_pssz_width, pssz_evolves_from};
    assert!(pssz_evolves_from::<first_shapes::BillingInit, BillingInit>());
    assert!(pssz_evolves_from::<
        first_shapes::TransactionStart,
        TransactionStart,
    >());
    assert!(pssz_evolves_from::<
        first_shapes::TransactionLimits,
        TransactionLimits,
    >());
    assert!(pssz_evolves_from::<
        first_shapes::TransactionUsage,
        TransactionUsage,
    >());
    assert!(pssz_evolves_from::<
        first_shapes::SettlementStored,
        SettlementStored,
    >());
    assert!(pssz_evolves_from::<
        first_shapes::QueueQuestion,
        QueueQuestion,
    >());

    assert!(auto_pssz_width::<BillingInit>() == 1);
    assert!(auto_pssz_width::<TransactionStart>() == 1);
    assert!(auto_pssz_width::<TransactionLimits>() == 1);
    assert!(auto_pssz_width::<TransactionUsage>() == 4);
    assert!(auto_pssz_width::<SettlementStored>() == 1);
    assert!(auto_pssz_width::<QueueQuestion>() == 1);

    use interface::billing_action_structs as args;
    assert!(auto_pssz_width::<args::startBilling>() == 1);
    assert!(auto_pssz_width::<args::startTransaction>() == 1);
    assert!(auto_pssz_width::<args::endTransaction>() == 4);
    assert!(auto_pssz_width::<args::settlementStored>() == 1);
    assert!(auto_pssz_width::<args::canPushTransaction>() == 1);
};

/// The actions of a billing service
///
/// `transact` calls them on the account its row names
/// (`BillingWrapper::call_to(account)`), the way it calls an auth service
/// by `auth_interface`. Services implement the interface by defining
/// actions with identical signatures; there is no trait.
#[crate::service(
    name = "i-billing",
    actions = "BillingActions",
    wrapper = "BillingWrapper",
    structs = "billing_action_structs",
    dispatch = false,
    pub_constant = false,
    psibase_mod = "crate"
)]
#[allow(non_snake_case, unused_variables)]
pub mod interface {
    /// THE FIRST CALL: `transact` makes it from inside
    /// `setBillingService`, after it has written the row that names the
    /// service. A service that counts what the chain holds takes its
    /// count here: `transact` tells it of what is stored after this
    /// action has returned, and of nothing before. A start that fails
    /// fails the set.
    ///
    /// A billing service takes it from `transact` alone.
    #[action]
    fn startBilling(facts: crate::services::billing::BillingInit) {
        unimplemented!()
    }

    /// A transaction begins: called once, where the transaction's
    /// authority is enforced, before the first action's authority is
    /// checked and under `transact`'s default run limit. What the service
    /// stores here is the system's own.
    ///
    /// THE ANSWER IS THE TRANSACTION'S FIRST LIMITS: `transact` applies it
    /// when the call returns. An answer that cannot be read fails the
    /// transaction; the shortest that reads is one byte, `00` (no limit
    /// named: the default stays). Between the return of this call and the
    /// call of `endTransaction` the service may set other limits with
    /// `transact::setTransactionLimits`.
    ///
    /// NOT called for the node's own transaction at a block's start, for
    /// the one transaction that names the billing service, nor while a
    /// chain boots.
    ///
    /// A billing service takes it from `transact` alone.
    #[action]
    fn startTransaction(
        start: crate::services::billing::TransactionStart,
    ) -> crate::services::billing::TransactionLimits {
        unimplemented!()
    }

    /// A transaction ends: called once, after its last action and the
    /// callbacks, with what it used. The service settles here; it may
    /// move tokens. A call that fails fails the transaction, and nothing
    /// else.
    ///
    /// It is also the end of a transaction this service was not called
    /// `startTransaction` in (a boot's, and the transaction that named
    /// this service beside other actions): `cpuNs` is 0 in exactly these.
    ///
    /// A billing service takes it from `transact` alone.
    #[action]
    fn endTransaction(usage: crate::services::billing::TransactionUsage) {
        unimplemented!()
    }

    /// What was stored while `endTransaction` ran, told ONLY where it has
    /// a net (objective bytes added and removed differ): nobody's charge.
    /// An ordinary transaction has none. It moves a count and should
    /// refuse nothing.
    ///
    /// A billing service takes it from `transact` alone.
    #[action]
    fn settlementStored(stored: crate::services::billing::SettlementStored) {
        unimplemented!()
    }

    /// Whether the queue may offer another transaction to the block being
    /// produced. Outside consensus; anybody may ask. The question names
    /// the block, because the service's rows may be of an earlier one.
    #[action]
    fn canPushTransaction(block: crate::services::billing::QueueQuestion) -> bool {
        unimplemented!()
    }
}
