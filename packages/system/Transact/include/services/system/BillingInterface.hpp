#pragma once

#include <cstdint>
#include <optional>
#include <vector>

#include <psibase/AccountNumber.hpp>
#include <psibase/block.hpp>
#include <psibase/db.hpp>
#include <psio/pssz.hpp>
#include <psio/reflect.hpp>

// THE INTERFACE OF A BILLING SERVICE.
//
// Transact is told which service bills (`setBillingService`), and calls that
// account by this interface, whatever account it is. No account is named
// here: a service is a billing service by declaring these actions with these
// arguments, and by being named in Transact's row. Used as
// `Actor<BillingInterface>(Transact::service, account)`, the way an auth
// service is called by `AuthInterface`. The twin of this file is
// rust/psibase/src/services/billing.rs.
//
//   startBilling(facts)               Transact, inside setBillingService
//   startTransaction(start) -> limits Transact, once for a transaction,
//                                     before the first authority is checked
//   endTransaction(usage)             Transact, once for a transaction, at
//                                     its end
//   settlementStored(stored)          Transact, after endTransaction, only
//                                     when something was stored net since the
//                                     reading endTransaction was told
//   canPushTransaction(block) -> bool the queue service, outside consensus
//
// There is no action for a block's start. The one call back a billing
// service makes is `Transact::setTransactionLimits`.
//
// HOW A RECORD OF THESE CALLS GROWS. Every action takes ONE argument, a
// record, and the records grow by the rule of the format and by no other.
// The rule, as the specification has it (external/psio/docs/pssz-spec.md,
// section 3.1):
//
//   "**Evolution and width.** W is fixed for the lifetime of a type. An
//   optional field may be appended (§7) only if it does not change W. A
//   type without an explicit cap therefore has only the slack between its
//   inferred bound and the top of its width class (255, 65 535). A type
//   that needs room for future optional fields must declare an explicit
//   cap large enough to cover them from the start."
//
// and, of what may change (section 7.5) and what may not (section 7.6):
//
//   "✓ Append a new **optional** field at the end."
//
//   "✓ **Widen** a length bound — raise a `max`, lower or drop a `min`,
//   replace `exact N` by a range that contains N, drop the bound — at the
//   member or at any position below it (§3.5), provided no offset width
//   changes anywhere (the member's own list / map / tuple, and the
//   record)."
//
//   "✗ **Tighten** a length bound — lower a `max`, raise or add a `min`,
//   add a bound where there was none, turn a range into `exact N` — at
//   any depth."
//
//   "✗ Lower a record's `max-dynamic-data`, or move it to another width
//   class."
//
// So a record here gains a member in one way: an optional member at its
// end, which the other side may ignore. An older reader drops a member it
// does not know and a newer one reads a member an older writer left out as
// absent. A change the other side MUST understand is not growth: it is a new
// action under a new name.
//
// THE CAPS ARE STATED FROM THE FIRST SHAPE. Five of the six records hold a
// few members of fixed size and declare maxDynamicData(253). Why 253 and not
// 255: an action's argument list is the tuple of its one argument, whose
// bound is the record's cap and 2 more, so with 253 the list is 1 byte wide
// like the record, and with 254 or 255 it would be 2 bytes wide. The
// specification would let such a cap rise to 255; THESE DO NOT MOVE, because
// the list that holds the record would change its width with them.
// TransactionUsage holds a list with no bound (what each root action
// stored), so it is 4 bytes wide from the first day, declares no cap, and
// takes any appended optional; its list of called services states its own
// bound, maxCalledServices.
//
// Each record's first shape is kept below as a frozen type
// (BillingFirstShapes), and the build fails unless the record of today is a
// later form of it by the format's own check, and unless each record and
// each argument list has the width of the first day.
// doc/consensus/vectors/billing-interface.json holds the bytes of one value
// of each, which both languages read.

namespace SystemService
{
   /// The cap of a record of the billing interface that holds members of
   /// fixed size only. It never moves.
   inline constexpr std::size_t billingRecordCap = 253;

   /// The most services an end record names: the most the node tells
   /// (`getCalledServices`: no limit of the count is above 64,
   /// doc/consensus/service-count.md, "What a privileged service is told").
   inline constexpr std::size_t maxCalledServices = 64;

   /// The argument of `startBilling`: the block a billing service is
   /// started in.
   struct BillingInit
   {
      /// The block's number
      psibase::BlockNum blockNum = 0;
      /// The block's time
      psibase::BlockTime blockTime = {};

      PSIO_REFLECT(BillingInit, blockNum, blockTime, maxDynamicData(253))
      friend bool operator==(const BillingInit&, const BillingInit&) = default;
   };

   /// The argument of `startTransaction`.
   struct TransactionStart
   {
      /// Who pays, unless the billing service itself knows better: the
      /// sender of the transaction's first action
      psibase::AccountNumber payer;
      /// Who acts: the sender of the transaction's first action. (The same
      /// account as `payer` today. Both are here because a member every
      /// billing service must be able to rely on cannot be added later.)
      psibase::AccountNumber actor;
      /// The length of the packed transaction in bytes; its proofs are not
      /// in it
      std::uint32_t netBytes = 0;
      /// The gas the transaction states for the checks of its claims, in
      /// the units a run is counted in; 0 with no claim
      std::uint64_t claimGas = 0;
      /// The block this run is in. A billing service is told of no block's
      /// start: this is how it learns that a block has begun.
      psibase::BlockNum blockNum = 0;
      /// That block's time
      psibase::BlockTime blockTime = {};

      PSIO_REFLECT(TransactionStart,
                   payer,
                   actor,
                   netBytes,
                   claimGas,
                   blockNum,
                   blockTime,
                   maxDynamicData(253))
      friend bool operator==(const TransactionStart&, const TransactionStart&) = default;
   };

   /// The answer of `startTransaction`, and the argument and the answer of
   /// `Transact::setTransactionLimits`. A member means the same in each
   /// place: absent is Transact's default.
   struct TransactionLimits
   {
      /// The longest this transaction may run where a block is produced, in
      /// nanoseconds from the start of its run; absent: Transact's default
      /// run limit
      std::optional<std::uint64_t> runNs;

      PSIO_REFLECT(TransactionLimits, runNs, maxDynamicData(253))
      friend bool operator==(const TransactionLimits&, const TransactionLimits&) = default;
   };

   /// The argument of `endTransaction`.
   struct TransactionUsage
   {
      /// The time of the run up to the reading, in nanoseconds; 0 where this
      /// service was not called `startTransaction` in the transaction (the
      /// clock is then not read)
      std::uint64_t cpuNs = 0;
      /// What the system's own bookkeeping stored in this transaction, up
      /// to the reading taken before this call, and what was stored where
      /// no billing service was told since a transaction was last ended:
      /// by blocks' starts, and after the last reading of an earlier
      /// transaction (the save of the event tree's root, which is the last
      /// thing of a transaction)
      psibase::StorageUsage systemStored;
      /// What each root action stored, in order
      std::vector<psibase::StorageUsage> storedByAction;
      /// The services that ran in the transaction up to this call, each
      /// once, the lowest number first: the node's own count
      /// (`getCalledServices`), which is the same on every node. Transact
      /// and the billing service are among them like any other, where they
      /// ran. At most maxCalledServices. (HANDED EMPTY TODAY: Transact does
      /// not ask the node yet. The member is here from the first shape so
      /// that asking changes no record.)
      std::vector<psibase::AccountNumber> calledServices;

      PSIO_REFLECT(TransactionUsage,
                   cpuNs,
                   systemStored,
                   storedByAction,
                   attr(calledServices, max<64>))
      friend bool operator==(const TransactionUsage&, const TransactionUsage&) = default;
   };

   /// The argument of `settlementStored`.
   struct SettlementStored
   {
      /// What was stored between the reading handed in `endTransaction` and
      /// the reading taken when that call returned
      psibase::StorageUsage stored;

      PSIO_REFLECT(SettlementStored, stored, maxDynamicData(253))
      friend bool operator==(const SettlementStored&, const SettlementStored&) = default;
   };

   /// The argument of `canPushTransaction`: the block the queue is asked
   /// for. (A billing service's rows may be of an earlier block when it is
   /// asked.)
   struct QueueQuestion
   {
      /// The number of the block being produced
      psibase::BlockNum blockNum = 0;
      /// That block's time
      psibase::BlockTime blockTime = {};

      PSIO_REFLECT(QueueQuestion, blockNum, blockTime, maxDynamicData(253))
      friend bool operator==(const QueueQuestion&, const QueueQuestion&) = default;
   };

   /// The actions of a billing service. Services implement the interface by
   /// defining actions with identical signatures.
   struct BillingInterface
   {
      /// THE FIRST CALL: Transact makes it from inside `setBillingService`,
      /// after it has written the row that names the service. A service
      /// that counts what the chain holds takes its count here: Transact
      /// tells it of what is stored after this action has returned, and of
      /// nothing before. A start that fails fails the set.
      ///
      /// A billing service takes it from Transact alone.
      void startBilling(BillingInit facts);

      /// A transaction begins: called once, where the transaction's
      /// authority is enforced, before the first action's authority is
      /// checked and under Transact's default run limit. What the service
      /// stores here is the system's own.
      ///
      /// THE ANSWER IS THE TRANSACTION'S FIRST LIMITS: Transact applies it
      /// when the call returns. An answer that cannot be read fails the
      /// transaction; the shortest that reads is one byte, `00` (no limit
      /// named: the default stays). Between the return of this call and the
      /// call of `endTransaction` the service may set other limits with
      /// `Transact::setTransactionLimits`.
      ///
      /// NOT called for the node's own transaction at a block's start, for
      /// the one transaction that names the billing service, nor while a
      /// chain boots.
      ///
      /// A billing service takes it from Transact alone.
      TransactionLimits startTransaction(TransactionStart start);

      /// A transaction ends: called once, after its last action and the
      /// callbacks, with what it used. The service settles here; it may
      /// move tokens. A call that fails fails the transaction, and nothing
      /// else.
      ///
      /// It is also the end of a transaction this service was not called
      /// `startTransaction` in (a boot's, and the transaction that named
      /// this service beside other actions): `cpuNs` is 0 in exactly these.
      ///
      /// A billing service takes it from Transact alone.
      void endTransaction(TransactionUsage usage);

      /// What was stored while `endTransaction` ran, told ONLY where it has
      /// a net (objective bytes added and removed differ): nobody's charge.
      /// An ordinary transaction has none. It moves a count and should
      /// refuse nothing.
      ///
      /// A billing service takes it from Transact alone.
      void settlementStored(SettlementStored stored);

      /// Whether the queue may offer another transaction to the block being
      /// produced. Outside consensus; anybody may ask. The question names
      /// the block, because the service's rows may be of an earlier one.
      bool canPushTransaction(QueueQuestion block);
   };
   PSIO_REFLECT(BillingInterface,
                method(startBilling, facts),
                method(startTransaction, start),
                method(endTransaction, usage),
                method(settlementStored, stored),
                method(canPushTransaction, block))

   /// THE FIRST SHAPE OF EACH RECORD, frozen. Nothing here ever changes: a
   /// record above is held to be a later form of its first shape, by the
   /// format's own check, where this file is compiled.
   namespace BillingFirstShapes
   {
      struct BillingInit
      {
         psibase::BlockNum  blockNum  = 0;
         psibase::BlockTime blockTime = {};
         PSIO_REFLECT(BillingInit, blockNum, blockTime, maxDynamicData(253))
      };

      struct TransactionStart
      {
         psibase::AccountNumber payer;
         psibase::AccountNumber actor;
         std::uint32_t          netBytes  = 0;
         std::uint64_t          claimGas  = 0;
         psibase::BlockNum      blockNum  = 0;
         psibase::BlockTime     blockTime = {};
         PSIO_REFLECT(TransactionStart,
                      payer,
                      actor,
                      netBytes,
                      claimGas,
                      blockNum,
                      blockTime,
                      maxDynamicData(253))
      };

      struct TransactionLimits
      {
         std::optional<std::uint64_t> runNs;
         PSIO_REFLECT(TransactionLimits, runNs, maxDynamicData(253))
      };

      struct TransactionUsage
      {
         std::uint64_t                       cpuNs = 0;
         psibase::StorageUsage               systemStored;
         std::vector<psibase::StorageUsage>  storedByAction;
         std::vector<psibase::AccountNumber> calledServices;
         PSIO_REFLECT(TransactionUsage,
                      cpuNs,
                      systemStored,
                      storedByAction,
                      attr(calledServices, max<64>))
      };

      struct SettlementStored
      {
         psibase::StorageUsage stored;
         PSIO_REFLECT(SettlementStored, stored, maxDynamicData(253))
      };

      struct QueueQuestion
      {
         psibase::BlockNum  blockNum  = 0;
         psibase::BlockTime blockTime = {};
         PSIO_REFLECT(QueueQuestion, blockNum, blockTime, maxDynamicData(253))
      };
   }  // namespace BillingFirstShapes

   // THE BUILD FAILS unless each record is a later form of its first shape
   // and has the width of the first day, and unless each action's argument
   // list has: 1 byte everywhere but at the end record, which is 4 wide
   // because it holds a list with no bound.
   static_assert(psio::pssz_evolves_from<BillingFirstShapes::BillingInit, BillingInit>);
   static_assert(psio::pssz_evolves_from<BillingFirstShapes::TransactionStart, TransactionStart>);
   static_assert(psio::pssz_evolves_from<BillingFirstShapes::TransactionLimits, TransactionLimits>);
   static_assert(psio::pssz_evolves_from<BillingFirstShapes::TransactionUsage, TransactionUsage>);
   static_assert(psio::pssz_evolves_from<BillingFirstShapes::SettlementStored, SettlementStored>);
   static_assert(psio::pssz_evolves_from<BillingFirstShapes::QueueQuestion, QueueQuestion>);

   static_assert(psio::auto_pssz_width_v<BillingInit> == 1);
   static_assert(psio::auto_pssz_width_v<TransactionStart> == 1);
   static_assert(psio::auto_pssz_width_v<TransactionLimits> == 1);
   static_assert(psio::auto_pssz_width_v<TransactionUsage> == 4);
   static_assert(psio::auto_pssz_width_v<SettlementStored> == 1);
   static_assert(psio::auto_pssz_width_v<QueueQuestion> == 1);

   static_assert(psio::max_dynamic_data_v<BillingInit> == billingRecordCap);
   static_assert(psio::max_dynamic_data_v<TransactionStart> == billingRecordCap);
   static_assert(psio::max_dynamic_data_v<TransactionLimits> == billingRecordCap);
   static_assert(!psio::max_dynamic_data_v<TransactionUsage>.has_value());
   static_assert(psio::max_dynamic_data_v<SettlementStored> == billingRecordCap);
   static_assert(psio::max_dynamic_data_v<QueueQuestion> == billingRecordCap);

   // (the argument lists, in the order of PSIO_REFLECT above)
   static_assert(psio::auto_pssz_width_v<psio::reflect<BillingInterface>::method_arg_tuple<0>> ==
                 1);
   static_assert(psio::auto_pssz_width_v<psio::reflect<BillingInterface>::method_arg_tuple<1>> ==
                 1);
   static_assert(psio::auto_pssz_width_v<psio::reflect<BillingInterface>::method_arg_tuple<2>> ==
                 4);
   static_assert(psio::auto_pssz_width_v<psio::reflect<BillingInterface>::method_arg_tuple<3>> ==
                 1);
   static_assert(psio::auto_pssz_width_v<psio::reflect<BillingInterface>::method_arg_tuple<4>> ==
                 1);
}  // namespace SystemService
