#pragma once

#include <algorithm>
#include <array>
#include <chrono>
#include <psibase/Service.hpp>
#include <psibase/claims.hpp>
#include <psibase/nativeTables.hpp>
#include <services/system/BillingInterface.hpp>

namespace SystemService
{
   /// Identify a service and method
   ///
   /// An empty `service` or `method` indicates a wildcard.
   using psibase::ServiceMethod;

   /// Authenticate actions
   ///
   /// [Transact] calls into auth services using this interface
   /// to authenticate senders of top-level actions and uses of
   /// [Transact::runAs]. Any service may become an auth
   /// service by implementing `AuthInterface`. Any account may
   /// select any service to be its authenticator. Be careful;
   /// this allows that service to act on the account's behalf and
   /// that service to authorize other accounts and services to
   /// act on the account's behalf. It can also can lock out that
   /// account. See `AuthSig` for a canonical example of
   /// implementing this interface.
   ///
   /// This interface can't authenticate non-top-level actions other
   /// than [Transact::runAs] actions. Most services shouldn't
   /// call or implement `AuthInterface`; use `getSender()`.
   ///
   /// Auth services shouldn't inherit from this struct. Instead,
   /// they should define methods with matching signatures.
   struct AuthInterface
   {
      /// See header
      ///
      /// The database is in read-only mode. This flag is only
      /// used for `topActionReq`.
      ///
      /// Auth services shouldn't try writing to the database if
      /// readOnly is set. If they do, the transaction will abort.
      /// Auth services shouldn't skip their check based on the
      /// value of the read-only flag. If they do, they'll hurt
      /// their users, either by allowing charging where it
      /// shouldn't be allowed, or by letting actions execute
      /// using the user's auth when they shouldn't.
      static constexpr uint32_t readOnlyFlag = 0x8000'0000;

      /// See header
      ///
      /// Transaction's first authorizer.
      ///
      /// This flag is set when checking the authorization of the
      /// sender of the first action of a transaction.
      static constexpr uint32_t firstAuthFlag = 0x4000'0000;

      /// See header
      ///
      /// A node's own gateway asks.
      ///
      /// With this flag a caller says that the question is asked at a
      /// door of this node, and not for a block. Three callers set it:
      /// Transact, for a transaction that came to this node over HTTP
      /// and is in no block yet (`checkFirstAuth` and `execTrx`, where a
      /// gateway is named); `r-transact`, for a request to sign in
      /// (`POST /login`); and `x-keys`, where a service of the node asks
      /// as an account (`askAs`). Transact never sets it for a
      /// transaction in a block, nor for one received from another node.
      ///
      /// The flag is the caller's word and no more. ANYBODY may send
      /// `checkAuthSys` to an auth service as an action, with this flag
      /// and with any `signedIn`, and that action runs in a block. So an
      /// auth service answers from chain state and its arguments alone,
      /// whether or not the flag is set, and reads nothing of the node's
      /// own under it: a service that did would give a block one result
      /// on one node and another on the next. (The tests of the gateway
      /// check send exactly that action in a block: `asked_each_way` in
      /// rust/node/psinode-native/tests/system_services.rs.)
      ///
      /// Most auth services take no notice of it: a key decides
      /// everywhere. A service that leaves an account to the node that
      /// hosts it answers by it. A service that passes the question on
      /// to another account's service passes the flag on unchanged.
      static constexpr uint32_t gatewayFlag = 0x2000'0000;

      /// Authenticate a top-level action or a `runAs` action
      ///
      /// * `flags`:          0 or more of the flag constants or'ed together
      /// * `sender`          The sender being requested for the action
      /// * `action`:         Action to authenticate
      /// * `claims`:         Claims in transaction (e.g. public keys)
      /// * `signedIn`:       The account whose sign-in the request carries,
      ///                     where a node's own gateway asks (`gatewayFlag`);
      ///                     otherwise none
      ///
      /// `signedIn` is the last argument and optional. A call that names
      /// nobody is, byte for byte, the call as it was before the argument,
      /// and an auth service that does not declare it reads the other
      /// four: only a service that answers by a sign-in declares it. A
      /// caller names it, as none where it has no sign-in to pass on.
      ///
      /// A YES BECAUSE OF `signedIn` NEEDS A YES WITH NO BIT. A block is
      /// applied with no gateway. So an auth service may answer yes
      /// because of `signedIn` only where its answer to the same question
      /// with no `gatewayFlag` is also yes: the bit and the sign-in only
      /// ever turn a yes into a no (as `auth-any` does for an account
      /// that is left to its host). A service that said yes at a gateway
      /// and no in a block would have a node let in what the block then
      /// refuses. And whoever sets the bit and names a sign-in of his
      /// choosing is then told nothing he would not be told with no bit.
      bool checkAuthSys(uint32_t                              flags,
                        psibase::AccountNumber                sender,
                        ServiceMethod                         action,
                        std::vector<psibase::Claim>           claims,
                        std::optional<psibase::AccountNumber> signedIn);

      /// Verify that a particular user is allowed to use a
      /// particular auth service. Allows auth services to use user
      /// whitelists.
      ///
      /// Called by Accounts.
      ///
      /// * `user`:  The user being checked
      // TODO: Return error message instead?
      void canAuthUserSys(psibase::AccountNumber user);

      // TODO(cpp-catch-up): the Rust declaration of this interface
      // (`auth_interface` of rust/psibase/src/services/transact.rs) has one
      // more action, `canActAsSys(child, parent) -> bool`, by which the
      // accounts service asks the auth service of a sub-account whether it
      // takes it that the sub-account acts as its primary account
      // (`accounts::setActAs`, gofractally/psibase#3612). No auth service
      // has to have it: one that does not fails the call.
      //
      // TODO(cpp-catch-up): and `isAuthSys` below has one more asker in the
      // Rust form of Transact. For an action of a transaction whose sender
      // is a sub-account that acts as its primary account, that form runs
      // the action as the primary where all of this holds, in this order:
      // (1) the primary has a row and is not held; (2) the action is not
      // one of the `accounts` service, nor of a service whose code holds
      // the privilege (`CodeRow::isPrivileged`: it can itself act as
      // another account, as `setcode`, `staged-tx` and `transact` can):
      // an action sent by a sub-account as its primary never reaches a
      // service that can itself act as another account, nor the accounts
      // service; (3) who decides for
      // the sub-account says yes (`checkAuthSys`, about the sub-account);
      // (4) who decides for the primary (`Accounts::decider`) answers yes
      // to `isAuthSys(primary, {primary}, the action's service and
      // method)`: the primary's own word is enough for the action; (5)
      // after both questions the rows of both accounts are what they were
      // before the first. An auth service says by its answer to
      // `isAuthSys` what a sub-account may do as its account.
      //
      // WHAT A PRIMARY GIVES BY THE BIT (the words a primary reads are at
      // the Rust declaration of `accounts::setActAs`): a sub-account it
      // lets act as it can do everything the primary's active key can,
      // in other accounts' records too, wherever a service takes its
      // sender's word and the primary's auth service does not keep the
      // action for control (the primary's seat in a shared account, its
      // word as a recovery partner; not, for a primary under auth-sig or
      // auth-multi, its place as a definer or a manager, which both
      // keep for control: `auth-multi::setDefiner`, `auth-dyn::set_mgmt`).
      // A sub-account acting as its primary can never give the primary
      // code: every action to a privileged service is refused, by (2).
      // What was done as the primary stays done when the bit is cleared,
      // and the primary is told nothing: that a transaction was applied
      // is said to the account that sent it.

      /// Get the accounts this auth service delegates authority to for a sender.
      ///
      /// * `sender`: The account whose delegations are being queried.
      /// * `method`: The service and method being authorized. Delegations may vary by method.
      ///
      /// Returns the accounts that must be consulted before this sender can be authorized.
      /// An empty result means the sender does not delegate to other accounts.
      std::vector<psibase::AccountNumber> getDlgsSys(psibase::AccountNumber       sender,
                                                     std::optional<ServiceMethod> method);

      /// Check whether a specified set of authorizer accounts are sufficient to authorize sending a
      /// transaction from a specified sender.
      ///
      /// * `sender`: The sender account for the transaction potentially being authorized.
      /// * `authorizers`: The set of accounts that have already authorized the execution of the transaction.
      /// * `method`: The service and method being authorized.
      ///
      /// Returns:
      /// * `true`: The authorizers are sufficient to authorize a transaction from the sender.
      /// * `false`: The authorizers are not sufficient to authorize a transaction from the sender.
      bool isAuthSys(psibase::AccountNumber              sender,
                     std::vector<psibase::AccountNumber> authorizers,
                     std::optional<ServiceMethod>        method);

      /// Check whether a specified set of rejecter accounts are sufficient to reject (cancel) a
      /// transaction from a specified sender.
      ///
      /// * `sender`: The sender account for the transaction potentially being rejected.
      /// * `rejecters`: The set of accounts that have already authorized the rejection of the
      ///               transaction.
      /// * `method`: The service and method being rejected.
      ///
      /// Returns:
      /// * `true`: The rejecters are sufficient to reject a transaction from the sender.
      /// * `false`: The rejecters are not sufficient to reject a transaction from the sender.
      bool isRejectSys(psibase::AccountNumber              sender,
                       std::vector<psibase::AccountNumber> rejecters,
                       std::optional<ServiceMethod>        method);
   };
   PSIO_REFLECT(AuthInterface,
                method(checkAuthSys, flags, sender, action, claims, signedIn),
                method(canAuthUserSys, user),
                method(getDlgsSys, sender),
                method(isAuthSys, sender, authorizers, method),
                method(isRejectSys, sender, rejecters, method)
                //
   )

   struct EventIndexerInterface
   {
      void startBlock();
      /// Indexes all new events. This is run automatically at the end of every transaction.
      void sync();
      // Gets the eventMerkle root and writes back any cached state
      auto saveMerkle() -> psibase::Checksum256;
   };
   PSIO_REFLECT(EventIndexerInterface, method(startBlock), method(sync), method(saveMerkle))

   /// What every verify service answers. `verifySys` returns `true` (the one
   /// byte 01) where it accepts and aborts otherwise. A caller takes `true`
   /// and nothing else: an answer that is no `bool` aborts the caller where
   /// it reads it, and "it did not abort" is never "it accepted"
   /// (doc/consensus/claims-build.md, 3.3).
   struct VerifyInterface
   {
      bool verifySys(psibase::Checksum256 transactionHash,
                     psibase::Claim       claim,
                     std::vector<char>    proof);
   };
   PSIO_REFLECT(VerifyInterface, method(verifySys, transactionHash, claim, proof))

   struct AuthTarget
   {
      psibase::AccountNumber                sender;
      std::optional<psibase::ServiceMethod> action;
      PSIO_REFLECT(AuthTarget, sender, action)
   };

   /// What a node's own gateway tells Transact of a transaction that came to
   /// the node over HTTP and is in no block yet
   ///
   /// It is the last, optional argument of [Transact::checkFirstAuth] and
   /// [Transact::execTrx]. A caller that names one says by that alone that a
   /// node's gateway asks: Transact then sets [AuthInterface::gatewayFlag] in
   /// every question it asks an auth service for that transaction, and passes
   /// `signedIn` on with it. A gateway that names nobody is not no gateway:
   /// the record is packed either way, and an account that is left to its
   /// host is refused.
   ///
   /// A caller that names none is answered as before, byte for byte. The
   /// entry a block's transactions are applied through takes no such
   /// argument, so nothing in a block is asked about with it.
   struct Gateway
   {
      /// The account whose sign-in the request carries, or none
      std::optional<psibase::AccountNumber> signedIn;
      PSIO_REFLECT(Gateway, signedIn)
   };

   struct TransactStatus
   {
      bool enforceAuth = true;

      std::optional<std::vector<psibase::Checksum256>> bootTransactions;
   };
   PSIO_REFLECT(TransactStatus, enforceAuth, bootTransactions)
   using TransactStatusTable = psibase::Table<TransactStatus, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(TransactStatusTable)

   // WHICH SERVICE BILLS (gofractally/psibase#3467). The one row names the
   // account of the service this one tells of every transaction (not of a
   // block's start: gofractally/psibase#3478), and which alone may set
   // the limits of a transaction it was started with
   // (`setTransactionLimits`). NO ROW IS NO BILLING: no call is made,
   // nothing is stored for it. The name of no billing service is written
   // in this service's code: only `setBillingService` writes the row, and
   // only this account sends it.
   struct BillingService
   {
      psibase::AccountNumber service;
   };
   PSIO_REFLECT(BillingService, service)
   using BillingServiceTable = psibase::Table<BillingService, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(BillingServiceTable)

   // The block `startBlock` last ran in: how a transaction's check tells
   // that the block it is in was started. (The block a transaction names
   // is looked up in the node's record of recent blocks, not here.)
   struct BlockSummary
   {
      std::uint32_t blockNum = 0;
   };
   PSIO_REFLECT(BlockSummary, blockNum)
   using BlockSummaryTable = psibase::Table<BlockSummary, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(BlockSummaryTable)

   // REPLAY PROTECTION (gofractally/psibase#2512; the per-second list of
   // #2475 is replaced by #2512). A transaction is applied at most once, by
   // one of two rules, which its signer chooses with `Tapos::sequenced_flag`.
   // An account needs no setting and may use both.
   //
   // SEQUENCED (flag set). `Tapos::expiration` is not a time: it carries a
   // sequence number of the account that sends the FIRST action. The
   // sequence must be above the last one that account used, which is a
   // field of the account's row in Accounts (`Account::txSequence`), and at
   // most `maxSequenceAhead` above the block's time in seconds: a wallet
   // signs max(now, the last it signed + 1), with no query. The transaction
   // must name a reference block in the short form, and is valid while the
   // head is at most `sequencedLifetimeBlocks` blocks after it. Nothing is
   // stored for the transaction: the account's row is rewritten at the
   // size it has.
   //
   // HASH (flag clear). `Tapos::expiration` is a time, after the block's
   // and at most `hashWindow` after it. The first 64 bits of the
   // transaction's id are kept in a row of their own (`AppliedTrx`) until
   // that time has passed.

   /// How far ahead of the block's time a transaction that is not
   /// sequenced may expire
   inline constexpr psibase::Seconds hashWindow{10};
   /// What a signer adds to the time of the HEAD block it has just read
   /// (never to its own clock) for the expiration of a transaction that is
   /// not sequenced. Two seconds less than `hashWindow`: the block that
   /// takes the transaction is later than the head the signer read.
   /// (`Tapos::HASH_SIGN_AHEAD_SECONDS` of the Rust library.)
   inline constexpr psibase::Seconds hashSignAhead{8};
   static_assert(hashSignAhead < hashWindow);
   /// The expiration a transaction that is not sequenced is signed with:
   /// `ahead` after the head block's time, which is a whole number of
   /// seconds (`Tapos::hash_expiration` of the Rust library). The sum is
   /// taken in 64 bits: an expiration is a 64-bit count of seconds, a
   /// block's time an unsigned 32-bit one.
   constexpr psibase::TimePointSec hashExpiration(psibase::BlockTime headTime,
                                                  psibase::Seconds   ahead = hashSignAhead)
   {
      return psibase::TimePointSec{psibase::Seconds{psibase::secondsOf(headTime)}} + ahead;
   }
   // (the Rust library's test of the same rule: a head at 1,800,000,000 s.
   // It was at 1,800,000,000.75 s while a block's time could have a part
   // of a second.)
   static_assert(hashExpiration(psibase::BlockTime{psibase::seconds32(1'800'000'000)}) ==
                 psibase::TimePointSec{psibase::Seconds{1'800'000'008}});
   /// How far above the block's time, in seconds, a sequence may be
   inline constexpr std::uint32_t maxSequenceAhead = 3600;
   /// A sequenced transaction is valid while the head is at most this many
   /// blocks after its reference block. (Below 128: the short form of a
   /// reference names a block by its number modulo 128.)
   inline constexpr std::uint32_t sequencedLifetimeBlocks = 120;
   /// The most rows of expired transactions a transaction removes before
   /// it adds its own
   inline constexpr int maxExpiredRemoved = 2;

   /// How many blocks the head is after the block a short-form reference
   /// names: the latest block, at or below the head, whose number is
   /// `refBlockIndex` modulo 128 (psibase/claims.hpp, namedBlock, for an
   /// index under 128). 0: the head itself. Never above 127.
   constexpr std::uint32_t referenceBlockAge(psibase::BlockNum headBlockNum,
                                             std::uint8_t      refBlockIndex)
   {
      return (headBlockNum - refBlockIndex) & 0x7f;
   }

   // ONE ROW FOR EACH TRANSACTION THAT IS NOT SEQUENCED, from when it is
   // applied until a later transaction removes it after its expiration.
   // The row is its key and nothing else: the expiration, in seconds, and
   // the first 64 bits of the transaction's id. (The value repeats the two
   // members, 12 bytes, as every table's does: 12 bytes under a key of 23.)
   //
   // CHECK AND RECORD, before anything of the transaction runs: remove up
   // to `maxExpiredRemoved` rows whose expiration has passed, oldest first;
   // the key present, "duplicate transaction"; otherwise the row is
   // written. A transaction whose expiration has passed is refused as
   // expired, so a row that is gone refuses nothing that could be applied.
   //
   // SIZE. Each transaction adds one row and removes up to two, so the
   // table falls towards the rows that have not expired: at most the
   // transactions of one `hashWindow`. When transactions stop, what is
   // left stays until later transactions remove it, two each. The start of
   // a block removes nothing.
   //
   // 64 BITS: two different transactions of one second whose ids begin
   // with the same 64 bits are one key, and the second of them is refused
   // as a duplicate; its sender signs it again.
   struct AppliedTrx
   {
      /// `Tapos::expiration`, in seconds
      std::uint32_t expiration;
      /// The first 64 bits of the transaction's id
      std::uint64_t id;

      using Key = psibase::CompositeKey<&AppliedTrx::expiration, &AppliedTrx::id>;

      static std::uint64_t id64(const psibase::Checksum256& id)
      {
         std::uint64_t result = 0;
         for (int i = 0; i < 8; ++i)
            result = (result << 8) | static_cast<std::uint8_t>(id[i]);
         return result;
      }
   };
   PSIO_REFLECT(AppliedTrx, definitionWillNotChange(), expiration, id)
   using AppliedTrxTable = psibase::Table<AppliedTrx, AppliedTrx::Key{}>;
   PSIO_REFLECT_TYPENAME(AppliedTrxTable)

   /// Whether a transaction that is not sequenced, with that id and
   /// expiration, is in the chain and has not been removed. (Also true, one
   /// time in 2^64, of another transaction of the same second.)
   template <typename Table>
   bool isApplied(const Table&                table,
                  psibase::TimePointSec       expiration,
                  const psibase::Checksum256& id)
   {
      auto seconds = expiration.time_since_epoch().count();
      if (seconds < 0 || seconds > std::int64_t{0xffff'ffff})
         return false;
      return table.template getIndex<0>()
          .get(std::tuple{static_cast<std::uint32_t>(seconds), AppliedTrx::id64(id)})
          .has_value();
   }

   enum class CallbackType : std::uint32_t
   {
      onTransaction,
      onBlock,
      onFailedTransaction,
   };

   struct Callbacks
   {
      CallbackType                 type;
      std::vector<psibase::Action> actions;
   };
   PSIO_REFLECT(Callbacks, type, actions)

   using CallbacksTable = psibase::Table<Callbacks, &Callbacks::type>;
   PSIO_REFLECT_TYPENAME(CallbacksTable)

   struct EventIndexer
   {
      psibase::AccountNumber service;
   };
   PSIO_REFLECT(EventIndexer, service)
   using EventIndexerTable = psibase::Table<EventIndexer, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(EventIndexerTable)

   struct SnapshotInfo
   {
      psibase::BlockTime lastSnapshot;
      psibase::Seconds   snapshotInterval;
   };
   PSIO_REFLECT(SnapshotInfo, lastSnapshot, snapshotInterval)
   using SnapshotInfoTable = psibase::Table<SnapshotInfo, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(SnapshotInfoTable)

   // THE DEFAULT RUN LIMIT (gofractally/psibase#3471). The one row holds
   // the time, in nanoseconds, that this service gives the run of a
   // transaction whose authority it checks, until the billing service sets
   // another for it (its answer to `startTransaction`, or
   // `setTransactionLimits`). NO ROW IS THE STARTING VALUE of the code
   // (`Transact::defaultRunLimitNs`). Only `setRunLimit` writes the row,
   // and only this account sends it.
   struct RunLimit
   {
      std::uint64_t nanoseconds;
   };
   PSIO_REFLECT(RunLimit, nanoseconds)
   using RunLimitTable = psibase::Table<RunLimit, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(RunLimitTable)

   // THE BYTES OF BLOCKS' STARTS (gofractally/psibase#3478). A block's
   // start is a transaction of the node's own, and no billing service is
   // called in it. What it stored in the objective databases, added and
   // removed as the node counted them, is kept in this one row until the
   // next transaction that is ended with the billing service, which hands
   // it on with its own end (`endTransaction`, in the system's bytes) and
   // takes the row away. So a billing service's measure of what the chain
   // holds does not drift, and nothing is called for it.
   //
   // THE SAME ROW KEEPS WHAT A TRANSACTION STORED AFTER THE LAST READING
   // ITS BILLING SERVICE WAS TOLD, which is the reading taken before its
   // end is called: what the end itself stored (a transaction has two
   // calls of its billing service, and none after the end), and what the
   // save of the event tree's root stored, which comes after everything
   // of the billing service has run (in a transaction that emitted an
   // event of the proven kind). Both are told with the next end.
   //
   // THE ROW IS THERE ONLY WHILE A BILLING SERVICE IS NAMED AND ONLY WHERE
   // SOMETHING WAS STORED NET. A chain that names no billing service
   // writes none; a start, or the tail of a transaction, that stored
   // nothing net writes nothing; where the row is there, the bytes join
   // what it holds; and it goes when another service is named or none is
   // (`setBillingService`). Its own bytes are in what it holds, from when
   // it is made.
   struct StartBytes
   {
      std::uint64_t added   = 0;
      std::uint64_t removed = 0;
   };
   PSIO_REFLECT(StartBytes, added, removed)
   using StartBytesTable = psibase::Table<StartBytes, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(StartBytesTable)

   /// All transactions enter the chain through this service
   ///
   /// This privileged service dispatches top-level actions to other
   /// services, checks TAPoS, sees that no transaction is applied twice
   /// (by the account's sequence or by the transaction's id, as its signer
   /// chose), and checks authorizations using [SystemService::AuthInterface].
   ///
   /// Other services use it to get information about the chain,
   /// current block, and head block. They also use it to call actions
   /// using other accounts' authorities via [runAs].
   struct Transact : psibase::Service
   {
      /// "transact"
      static constexpr auto service = psibase::AccountNumber("transact");

      /// Flags this service must run with
      static constexpr uint64_t serviceFlags = psibase::CodeRow::isPrivileged;

      using Tables = psibase::ServiceTables<TransactStatusTable,
                                            BillingServiceTable,
                                            BlockSummaryTable,
                                            AppliedTrxTable,
                                            CallbacksTable,
                                            EventIndexerTable,
                                            SnapshotInfoTable,
                                            RunLimitTable,
                                            StartBytesTable>;

      /// The default run limit where the row is absent: 200 ms
      static constexpr std::uint64_t defaultRunLimitNs = 200'000'000;
      /// The least the row may be set to: 50 ms
      static constexpr std::uint64_t leastRunLimitNs = 50'000'000;

      /// This action enables the boot procedure to be split across multiple blocks
      ///
      /// It is only called once, immediately after the boot transaction.
      ///
      /// `bootTransactions` defines the list of subsequent transaction hashes to which
      /// the node operator is committing as part of the boot sequence. The subsequent
      /// transactions listed must then be pushed in order, and no other transactions
      /// will be accepted until [finishBoot] is run.
      void startBoot(psio::pssz_view<std::vector<psibase::Checksum256>> bootTransactions);

      /// Only called once during chain initialization
      ///
      /// This enables the auth checking system. Before this point, `Transact`
      /// allows all transactions to execute without auth checks. After this point,
      /// `Transact` uses [AuthInterface::checkAuthSys] to authenticate
      /// top-level actions and [AuthInterface::isAuthSys] to authenticate
      /// uses of [runAs].
      void finishBoot();

      /// Called by native code at the beginning of each block
      void startBlock();

      /// Called by RTransact to execute a transaction speculatively
      ///
      /// * `gateway`: what the node's gateway tells of the transaction,
      ///   where it came to this node over HTTP ([Gateway]); otherwise
      ///   none. With one, every sender's auth service is asked with
      ///   [AuthInterface::gatewayFlag] and the gateway's `signedIn`.
      ///
      /// `gateway` is the last argument and optional: a call that names
      /// none is, byte for byte, the call as it was before the argument.
      void execTrx(psio::pssz_view<psio::shared_pssz<psibase::Transaction>> transaction,
                   bool                                                          speculative,
                   std::optional<Gateway>                                        gateway);

      /// Sets the time between snapshots
      ///
      /// A value of 0 will disable snapshots. This is a chain-wide
      /// setting because snapshots are signed by the block producers.
      void setSnapTime(uint32_t seconds);

      /// Sets the most bytes of transactions a block may hold
      ///
      /// A transaction counts for its packed size plus its proofs. A block
      /// with a single transaction is exempt, so one large transaction can
      /// always be included. This is a consensus rule: validators reject a
      /// block that breaks it. The new limit applies from the next block.
      void setMaxBlockSize(uint32_t bytes);

      /// Sets the most UI events a block may emit
      ///
      /// A transaction that would take a block over the limit does not fit
      /// in it. This is a consensus rule: every node counts, whether or not
      /// it keeps UI events. The new limit applies from the next block.
      void setMaxUiEvents(uint32_t count);

      /// Sets the most history events a block may emit. As setMaxUiEvents.
      void setMaxHistoryEvents(uint32_t count);

      /// Sets how deep calls between services may nest
      ///
      /// The depth is that of the chain of calls open at once below the
      /// action the node started (this service's, for a transaction): a
      /// service calling a service, itself included, and the calls the
      /// node makes for a service. It is not the number of calls. A write
      /// is not a call and costs no depth (gofractally/psibase#2437).
      /// The call that would be one deeper fails, and with it
      /// the transaction: "call depth exceeded: at most N nested calls".
      /// The same limit holds for everything else a node runs: callbacks,
      /// signature verification, queries.
      ///
      /// From `ConfigRow::callDepthFloor` to `ConfigRow::callDepthCeiling`
      /// (14): deeper than that a trace has no encoding, and lower than
      /// the floor the producers' own transaction that sets it could not
      /// run again. The node refuses a row outside the range whoever
      /// writes it. This is a consensus rule; the new limit applies from
      /// the next transaction.
      void setMaxCallDepth(uint32_t depth);

      /// Sets how many distinct services one transaction may call
      ///
      /// A transaction's service count is the number of distinct service
      /// names that receive a call while it executes: this service, the
      /// services that authorize, meter and record the transaction, and
      /// every service an action reaches; each once, at its first call,
      /// whatever becomes of the call (doc/consensus/service-count.md is
      /// the definition). A call to a service not yet counted, when the
      /// count is at the limit, fails and with it the transaction:
      /// "service limit exceeded: at most N services in one transaction".
      /// Calls in RPC or callback mode are not counted.
      ///
      /// From `ConfigRow::servicesPerTransactionFloor` (16) to
      /// `ConfigRow::servicesPerTransactionCeiling` (64), and no lower
      /// than the floor plus the number of distinct services the
      /// objective callbacks name: those are counted in every
      /// transaction, also in the one that calls this again. This is a
      /// consensus rule; the new limit applies from the next transaction.
      void setMaxServicesPerTransaction(uint32_t count);

      /// Adds a callback that will be run whenever the trigger happens.
      /// - onTransaction is run at the end of every transaction
      /// - onBlock runs at the end of every block
      ///
      /// Objective callbacks are run by the transaction service and
      /// must have this service as the sender. If an objective callback
      /// fails, it will abort the block or transaction.
      ///
      /// Subjective callbacks are run by native and must have no sender.
      ///
      /// Callbacks are unique. `addCallback` will have no effect if an
      /// identical callback is already registered.
      ///
      /// The order in which callbacks are executed is unspecified.
      ///
      /// An objective callback runs in every transaction and the service
      /// it names counts towards every transaction's service limit. It is
      /// refused if the limit would then be below
      /// `ConfigRow::servicesPerTransactionFloor` plus the number of
      /// distinct services the objective callbacks name: raise
      /// `maxServicesPerTransaction` first.
      void addCallback(CallbackType type, bool objective, psibase::Action action);
      /// Removes an existing callback
      void removeCallback(CallbackType type, bool objective, psibase::Action action);

      /// Registers an event index service
      void regEvIdx(psibase::AccountNumber service);

      /// Run `action` using `action.sender's` authority
      ///
      /// Also adds `allowedActions` to the list of actions that `action.service`
      /// may perform on `action.sender's` behalf, for as long as this call to
      /// `runAs` is in the call stack. Use `""` for `service` in
      /// `allowedActions` to allow use of any service (danger!). Use `""` for
      /// `method` to allow any method. The caller must be able to authorize
      /// all actions in `allowedActions`.
      ///
      /// Returns the action's return value, if any.
      ///
      /// This will succeed if any of the following are true:
      /// * `getSender() == action.sender's authService`
      /// * `action.sender` is `getSender()` or a subaccount of `getSender()`
      /// * The auth service of `action.sender` allows `getSender()` to authorize the action
      /// * An existing `runAs` is currently on the call stack, `getSender()` matches
      ///   `action.service` on that earlier call, and `action` matches
      ///   `allowedActions` from that same earlier call.
      std::vector<char> runAs(psibase::Action action, std::vector<ServiceMethod> allowedActions);

      /// Returns true if all the actions can be authorized by authorizers.
      /// This does not include any of the special rules of `runAs`.
      bool isAuth(std::vector<AuthTarget> actions, std::vector<psibase::AccountNumber> authorizers);

      /// Checks authorization for the sender of the first action
      ///
      /// * `gateway`: what the node's gateway tells of the transaction,
      ///   where it came to this node over HTTP ([Gateway]); otherwise
      ///   none. With one, the sender's auth service is asked with
      ///   [AuthInterface::gatewayFlag] and the gateway's `signedIn`.
      ///
      /// `gateway` is the last argument and optional: a call that names
      /// none is, byte for byte, the call as it was before the argument.
      ///
      /// ANYBODY MAY ASK, with any gateway: this is a question. It stores
      /// nothing and its answer lets nothing through; a caller that names
      /// a sign-in nobody made learns what that account's auth service
      /// would answer, which anybody can ask that service itself.
      bool checkFirstAuth(psibase::Checksum256                   id,
                          psio::pssz_view<psibase::Transaction> transaction,
                          std::optional<Gateway>                gateway);

      /// Names the service that bills, or none (gofractally/psibase#3467).
      ///
      /// While one is named, this service tells it of every transaction
      /// in two calls (`startTransaction` and `endTransaction`: the
      /// interface of `BillingInterface.hpp`, sent to the account named
      /// here), and takes `setTransactionLimits` from it alone. While
      /// none is named it makes none of these calls and stores nothing
      /// for them: a chain that never sends this has no billing.
      ///
      /// NO BILLING SERVICE IS CALLED AT A BLOCK'S START
      /// (gofractally/psibase#3478), and none in THE ONE TRANSACTION THAT
      /// NAMES THE BILLING SERVICE: a transaction of exactly this one
      /// action, sent by `transact` (`isSetBillingService`). So a billing
      /// service that ABORTS IN ITS CALLS OR HAS NO CODE stops no block,
      /// and the transaction that takes it away is not stopped by it.
      /// (One that DOES NOT RETURN from a call is not held by this: the
      /// run in which the queue asks it has no time limit in either node
      /// program, and a limit a billing service sets has no upper bound.
      /// gofractally/psibase#3507.) That transaction is a transaction in
      /// everything else: its authority is checked, the default run limit
      /// is armed for it, it is recorded as applied, and the service it
      /// names is started.
      ///
      /// THE WAY OUT ON A BOOTED CHAIN IS THAT ONE TRANSACTION, SIGNED BY
      /// ENOUGH PRODUCERS. There `transact` answers to `root`, and `root`
      /// to the producers' strong threshold: the transaction carries the
      /// claims of that many producers' own accounts. A PROPOSAL IS NOT A
      /// WAY OUT: a proposal's own transactions are billed, and are
      /// stopped by the service they mean to remove.
      ///
      /// The sender must be `transact` itself. No service turns itself on.
      ///
      /// THE FIRST CALL. A service that is named is called here, once, in
      /// this action, after the row is written: `startBilling`, the start
      /// action of the billing interface, with the block it is started in.
      /// What a billing service is called with, and what it must hold its
      /// start to, is listed in one place: `BillingInterface.hpp` (in
      /// Rust, `psibase::services::billing`). If the start action aborts
      /// the set fails with it. In a transaction that is ended with the
      /// service (one that holds this action beside others), what the
      /// transaction stored up to the return of the start action is not
      /// told at its end, and what it stores after is; its `cpuNs` is 0,
      /// for the service was not started in it. THE ONE TRANSACTION above
      /// has no end. The record of its application is written before its
      /// action runs, so a service that counts what the chain holds in
      /// its start has counted it; what the transaction stores after the
      /// start has returned (its tail, after the action) is told to
      /// nobody.
      ///
      /// None calls nobody. A set from one service to another calls the new
      /// one only. A set that names the service that is set already changes
      /// nothing and calls nobody.
      ///
      /// THE NULL ACCOUNT SAYS NONE, and is the one form of it, here and in
      /// what `getBillingService` answers: it takes the row away, and no
      /// row is kept that names nobody.
      void setBillingService(psibase::AccountNumber service);

      /// The service that bills, or the null account where none is named
      psibase::AccountNumber getBillingService();

      /// Sets the default run limit, in nanoseconds
      /// (gofractally/psibase#3471).
      ///
      /// THE DEFAULT RUN LIMIT is the time the run of a transaction is
      /// given. This service arms it (the host call `setMaxCpuTime`, which
      /// costs a block nothing) for every transaction whose authority it
      /// checks, before that check, with or without a billing service: not
      /// for the transactions of a chain's first block, nor for the node's
      /// own transaction at the start of a block. A billing service that
      /// is named (`setBillingService`) may set another limit for a
      /// transaction it is started with (its answer to `startTransaction`,
      /// and `setTransactionLimits`), longer or shorter; the limit set
      /// last holds.
      ///
      /// It is 200,000,000 (200 ms) until this is sent. The sender must be
      /// `transact` itself. A limit under 50,000,000 (50 ms) is refused:
      /// the transaction that sets it again runs under it too.
      ///
      /// The limit acts only where a block is being produced and is no
      /// rule of blocks: a node that applies a block applies none.
      void setRunLimit(std::uint64_t nanoseconds);

      /// The default run limit, in nanoseconds
      std::uint64_t getRunLimit();

      /// THE ONE CALL BACK OF A BILLING SERVICE: sets the limits of the
      /// transaction being run, in the place of those the service answered
      /// `startTransaction` with (`BillingInterface.hpp`). An absent
      /// `runNs` is the default run limit again. The limit acts only where
      /// a block is being produced (issue gofractally/psibase#2217 is what
      /// it serves: a limit raised in the middle of a transaction, after a
      /// purchase).
      ///
      /// REFUSED with `Wrong sender` for every sender but the service this
      /// transaction was started with: not the service the row names where
      /// the transaction was not started with it (a boot's transaction,
      /// the one transaction that names the billing service, a service
      /// named by an action of this transaction), and nobody where none is
      /// named. REFUSED with `no transaction was started` outside the
      /// stretch between the return of `startTransaction` and the call of
      /// `endTransaction`: from inside either of those two calls.
      ///
      /// No value is refused. THE ANSWER IS THE LIMITS IN FORCE after the
      /// call, `runNs` always named.
      TransactionLimits setTransactionLimits(TransactionLimits limits);

      /// Indicates whether the caller has outstanding work
      ///
      /// All outstanding work must be completed by the end of the
      /// transaction or the transaction will fail. This is useful
      /// for implementing paired actions that need to run in
      /// the same transaction.
      void setWork(bool work);

      /// Get the currently executing transaction
      psio::pssz_view<psibase::Transaction> getTransaction() const;

      /// Returns true if running a transaction
      bool isTransaction() const;

      /// Get the current block header
      psibase::BlockHeader currentBlock() const;

      /// Get the head block header
      ///
      /// This is *not* the currently executing block.
      /// See [currentBlock].
      psibase::BlockHeader headBlock() const;

      /// What a signer reads before it signs: the block to name, with its
      /// whole id, the head's time and the pair its budget is counted in
      /// (psibase/claims.hpp, SigningHead).
      psibase::SigningHead signingHead();

      struct Events
      {
         struct History
         {
            /// Emitted at the start of each block
            void blockStart(psibase::BlockNum blockNum, psibase::BlockTime blockTime) {}
            /// A transaction was applied (gofractally/psibase#2311): to
            /// the accounts its top-level actions were sent as and nobody
            /// else. An event names at most 64 accounts: a transaction
            /// with more distinct senders is announced with one event for
            /// each 64 of them, in action order, each with the same id,
            /// so every sender is in exactly one
            /// (gofractally/psibase#2720). Whoever signs
            /// for an account matches the id against what it signed: one
            /// it does not know was signed somewhere else. A transaction
            /// that fails emits nothing; it is in no block.
            void applied(psibase::Audience who, psibase::Checksum256 id) {}
         };
      };
   };
   PSIO_REFLECT(Transact,
                method(startBoot, bootTransactions),
                method(finishBoot),
                method(startBlock),
                method(execTrx, transaction, speculative, gateway),
                method(setSnapTime, seconds),
                method(setMaxBlockSize, bytes),
                method(setMaxUiEvents, count),
                method(setMaxHistoryEvents, count),
                method(setMaxCallDepth, depth),
                method(setMaxServicesPerTransaction, count),
                method(addCallback, type, objective, action),
                method(removeCallback, type, objective, action),
                method(regEvIdx, service),
                method(runAs, action, allowedActions),
                method(isAuth, actions, authorizers),
                method(checkFirstAuth, id, transaction, gateway),
                method(setBillingService, service),
                method(getBillingService),
                method(setRunLimit, nanoseconds),
                method(getRunLimit),
                method(setTransactionLimits, limits),
                method(setWork, work),
                method(getTransaction),
                method(isTransaction),
                method(currentBlock),
                method(headBlock),
                method(signingHead)
                //
   )

   PSIBASE_REFLECT_TABLES(Transact, Transact::Tables)
   PSIBASE_REFLECT_HISTORY_EVENTS(Transact,
                                  method(blockStart, blockNum, blockTime),
                                  method(applied, who, id));
   PSIBASE_PUBLIC_EVENT(Transact::Events::History::blockStart)

   // The status will never be nullopt during transaction execution or during RPC.
   // It will be nullopt when called by a test wasm before the genesis transaction
   // is pushed.
   inline const std::optional<psibase::StatusRow>& getOptionalStatus()
   {
#ifdef COMPILING_TESTS
      static std::optional<psibase::StatusRow> status;
      // The status row changes during test execution, so always read fresh
      status = psibase::Native::tables(psibase::KvMode::read).open<psibase::StatusTable>().get({});
      return status;
#else
      // Most fields in the status row don't change during transaction execution.
      // Configuration may change, but most code doesn't read that. No fields change
      // during RPC.
      static const auto status =
          psibase::Native::tables(psibase::KvMode::read).open<psibase::StatusTable>().get({});
      return status;
#endif
   }

   inline const psibase::StatusRow& getStatus()
   {
      auto& status = getOptionalStatus();
#ifdef COMPILING_TESTS
      psibase::check(status.has_value(), "missing status record");
#endif
      return *status;
   }

   // Get the current block summary. Update the in-memory copy if needed;
   // doesn't write the changed row back.
   inline const BlockSummary& getBlockSummary()
   {
      static std::optional<BlockSummary> summary;

#ifndef COMPILING_TESTS
      // We only skip work when not running a test wasm. Test wasms can't
      // skip since we don't know when blocks were pushed.
      if (summary)
         return *summary;
#endif

      auto table =
          Transact::Tables(Transact::service, psibase::KvMode::read).open<BlockSummaryTable>();
      auto idx = table.getIndex<0>();
      summary  = idx.get(std::tuple<>{});
      if (!summary)
         summary.emplace();

      // If we've reached here, and
      // * We're in Transact::startBlock(): this update hasn't been done yet.
      // * We're handling an RPC request: this update hasn't been done yet.
      //   RPC starts a temporary new block, but since it can't write,
      //   RPC doesn't call Transact::startBlock().
      // * We're in a test wasm: we don't know when a new block has been pushed, so
      //   always do this update.
      // * All other cases: this update has already been done, but is safe to repeat.

      auto& stat = getOptionalStatus();
      if (stat)
      {
         summary->blockNum = stat->current.blockNum;
      }
      return *summary;
   }  // getBlockSummary()

   // The chain's claim gas record (psibase/nativeTables.hpp, ClaimGasRow):
   // the one row of native table 32, or, where there is none, the record
   // of a chain that never set a pair. One row read.
   inline psibase::claim_gas::Record claimGasRecord()
   {
      auto row =
          psibase::Native::tables(psibase::KvMode::read).open<psibase::ClaimGasTable>().get({});
      return (row ? *row : psibase::ClaimGasRow{}).record();
   }

   // What a signer reads before it signs (psibase/claims.hpp,
   // SigningHead), from the status row and the node's record of recent
   // blocks. Before there is a head: the record of no block, usable for
   // the transactions of the genesis block (index 0, nothing named).
   // THE PAIR IS THE ONE IN FORCE FOR THE BLOCK THE ANSWER NAMES
   // (claim_gas::inForce), which is what a transaction that names that
   // block is held to (doc/consensus/claims-build.md, 4.2, "The head a
   // signer reads"): the pair before the last change where the block
   // named is before the block that changed it. As the Rust build answers
   // it (`signing_head`, service-rs/src/state.rs).
   inline psibase::SigningHead signingHead()
   {
      auto& stat = getOptionalStatus();
      if (!(stat && stat->head))
         return {};
      auto record =
          psibase::Native::tables(psibase::KvMode::read).open<psibase::RecentBlockTable>();
      const auto  gas  = claimGasRecord();
      const auto& head = *stat->head;
      auto        named =
          psibase::signingHead(head.header.blockNum, head.blockId,
                               std::chrono::floor<psibase::Seconds>(head.header.time),
                               head.header.commitNum, gas.current,
                               [&](std::uint8_t slot) -> std::optional<psibase::Checksum256>
                               {
                                  auto row = record.get(slot);
                                  if (!row)
                                     return std::nullopt;
                                  return row->blockId;
                               });
      const auto pair     = psibase::claim_gas::inForce(gas, named.refBlockNum);
      named.claimGasLimit = pair.limit;
      named.claimGasSetup = pair.setup;
      return named;
   }

   inline bool isStartBlock(psio::pssz_view<psibase::Action> act)
   {
      return act.sender() == psibase::AccountNumber{} && act.service() == Transact::service &&
             act.method() == psibase::MethodNumber{"startBlock"};
   }
   inline bool isStartBlock(psio::pssz_view<psibase::Transaction> tx)
   {
      return tx.actions().size() == 1 && isStartBlock(tx.actions()[0]);
   }

   // THE ONE TRANSACTION THAT NAMES THE BILLING SERVICE
   // (gofractally/psibase#3478): exactly one action, `setBillingService`
   // of `transact`, sent by the account `transact`. It makes none of a
   // transaction's calls to a billing service, and the queue asks no
   // billing service before it hands it out. The same action from another
   // sender, or beside another action, is an ordinary transaction.
   inline bool isSetBillingService(psio::pssz_view<psibase::Action> act)
   {
      return act.sender() == Transact::service && act.service() == Transact::service &&
             act.method() == psibase::MethodNumber{"setBillingService"};
   }
   inline bool isSetBillingService(psio::pssz_view<psibase::Transaction> tx)
   {
      return tx.actions().size() == 1 && isSetBillingService(tx.actions()[0]);
   }
}  // namespace SystemService
