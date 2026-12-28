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
    /// What the system's own bookkeeping stored in this transaction, and
    /// what blocks' starts stored since a transaction was last ended
    pub systemStored: StorageUsage,
    /// What each root action stored, in order
    pub storedByAction: Vec<StorageUsage>,
    /// The services that ran in the transaction up to this call, each
    /// once, the lowest number first: the node's own count
    /// (`getCalledServices`), which is the same on every node. `transact`
    /// and the billing service are among them like any other, where they
    /// ran. At most [`MAX_CALLED_SERVICES`].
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
