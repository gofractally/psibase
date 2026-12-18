#pragma once

#include <algorithm>
#include <array>
#include <chrono>
#include <psibase/Service.hpp>
#include <psibase/nativeTables.hpp>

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
      /// The service is asked as the account's OWNER
      /// (gofractally/psibase#2593).
      ///
      /// An account has a manager and an owner, each an auth service
      /// (`Accounts::setManager`, `Accounts::setOwner`); an account with
      /// no owner set has one authority, its manager, which is then also
      /// its owner. [Transact] asks in this order:
      ///
      /// * An owner-level action: the owner only, with this flag. The
      ///   manager is not asked. (No owner set: the manager's service,
      ///   with this flag.)
      /// * Any other action: the manager, without this flag. Only if it
      ///   answers `false`, and an owner is set: the owner, with this
      ///   flag.
      ///
      /// The owner-level actions of an account are `Accounts::setManager`,
      /// `Accounts::setOwner`, `Transact::runAs`, any action the account
      /// sends to `setcode` (its code speaks as the account), and any
      /// action it sends to the service that is its manager. An action the
      /// account sends to its OWNER, where that is another service, is
      /// not told apart by [Transact]: the manager is asked first. A
      /// service that may sit in an owner slot guards its own settings
      /// with [requireOwnerAuthority].
      ///
      /// The flag lets one service that is both the manager and the owner
      /// of an account tell which it is asked as. A service with no
      /// notion of an owner ignores it. A service must answer `false`,
      /// not abort, to let the owner be asked after it.
      static constexpr uint32_t ownerFlag = 0x2000'0000;

      /// Authenticate a top-level action or a `runAs` action
      ///
      /// * `flags`:          0 or more of the flag constants or'ed together
      /// * `sender`          The sender being requested for the action
      /// * `action`:         Action to authenticate
      /// * `claims`:         Claims in transaction (e.g. public keys)
      bool checkAuthSys(uint32_t                    flags,
                        psibase::AccountNumber      sender,
                        ServiceMethod               action,
                        std::vector<psibase::Claim> claims);

      /// Verify that a particular user is allowed to use a
      /// particular auth service. Allows auth services to use user
      /// whitelists.
      ///
      /// Called by Accounts.
      ///
      /// * `user`:  The user being checked
      // TODO: Return error message instead?
      void canAuthUserSys(psibase::AccountNumber user);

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
                method(checkAuthSys, flags, sender, action, claims),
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

   struct VerifyInterface
   {
      void verifySys(psibase::Checksum256 transactionHash,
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

   struct TransactStatus
   {
      bool enforceAuth = true;

      std::optional<std::vector<psibase::Checksum256>> bootTransactions;
   };
   PSIO_REFLECT(TransactStatus, enforceAuth, bootTransactions)
   using TransactStatusTable = psibase::Table<TransactStatus, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(TransactStatusTable)

   struct ResMonitoringConfig
   {
      bool enabled = false;
   };
   PSIO_REFLECT(ResMonitoringConfig, enabled)
   using ResMonitoringConfigTable = psibase::Table<ResMonitoringConfig, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(ResMonitoringConfigTable)

   // This table tracks block suffixes to verify TAPOS
   struct BlockSummary
   {
      std::array<uint32_t, 256> blockSuffixes;
      std::uint32_t             blockNum;
   };
   PSIO_REFLECT(BlockSummary, blockSuffixes, blockNum)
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
   /// `refBlockIndex` modulo 128 (the block whose suffix BlockSummary holds
   /// at that index). 0: the head itself. Never above 127.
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
                                            ResMonitoringConfigTable,
                                            BlockSummaryTable,
                                            AppliedTrxTable,
                                            CallbacksTable,
                                            EventIndexerTable,
                                            SnapshotInfoTable>;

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
      void execTrx(psio::pssz_view<psio::shared_pssz<psibase::Transaction>> transaction,
                   bool                                                          speculative);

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
      ///
      /// An authorizer stands behind the question as a MANAGER does
      /// (gofractally/psibase#2593): that covers an owner-level action
      /// only where the account concerned set no owner. A target with no
      /// action is asked about as an owner (any action). The level is kept
      /// along a chain of accounts: an owner-level action is authorized
      /// only where every account along it stands behind it as an owner.
      bool isAuth(std::vector<AuthTarget> actions, std::vector<psibase::AccountNumber> authorizers);

      /// Runs `action` as its sender if `authorizers` stand behind the
      /// sender for it, as [isAuth] says of them (as managers; the level
      /// is kept along a chain), and aborts if they do not. The action
      /// runs under the authority they reached: [authorizedAsOwner] is
      /// true for it only if that is the sender's owner's.
      ///
      /// For a service that collects approvals and runs what was approved
      /// (staged transactions). Only a privileged service may call this.
      std::vector<char> runAsAuthorized(psibase::Action                     action,
                                        std::vector<psibase::AccountNumber> authorizers);

      /// Checks authorization for the sender of the first action
      bool checkFirstAuth(psibase::Checksum256                   id,
                          psio::pssz_view<psibase::Transaction> transaction);

      /// Enable/disable resource monitoring
      void resMonitoring(bool enable);

      /// Returns true if resource monitoring is enabled
      bool isResMonitoring();

      /// Marks what is stored from here on as the system's own, not the
      /// transaction's payer's (`enable`), until it is called again with
      /// `false` or the transaction's last action returns
      /// (gofractally/psibase#2437). The resource service brackets with it
      /// the taking of a fuel escrow and the credit row that makes: what
      /// is stored between the two calls is accounted on the capacity
      /// curve and charged to nobody. Callable only by the VirtualServer
      /// service.
      void systemWrite(bool enable);

      /// Indicates whether the caller has outstanding work
      ///
      /// All outstanding work must be completed by the end of the
      /// transaction or the transaction will fail. This is useful
      /// for implementing paired actions that need to run in
      /// the same transaction.
      void setWork(bool work);

      /// Get the currently executing transaction
      psio::pssz_view<psibase::Transaction> getTransaction() const;

      /// Whether the action now running, sent by `account` to the service
      /// that calls this, runs under the authority of `account`'s OWNER
      /// (gofractally/psibase#2593): its owner was the one that let it
      /// through. That is so for
      ///
      /// * a top-level action that was approved with
      ///   `AuthInterface::ownerFlag` (an owner-level action, or one the
      ///   manager refused and the owner approved);
      /// * a top-level action the manager approved, of an account that has
      ///   no owner set: its manager is its owner;
      /// * the action of a [runAs] requested by the account's owner
      ///   service, or by the account its name is a sub-account of
      ///   (whoever sent the action that account's code runs in: the
      ///   primary account's code is its sub-accounts' owner), or
      ///   authorized through the owner's `isAuthSys`, or covered by a
      ///   consent (`allowedActions`) that was given with the owner's
      ///   authority;
      /// * the action of a [runAs] that the account itself SENT (as a
      ///   transaction's action, or as the action of a `runAs`) and that
      ///   its owner let through.
      ///
      /// It is false for any other call: one approved by the manager of an
      /// account that has an owner set; one a service makes directly, the
      /// account's own code included; a [runAs] the account's code
      /// requests for the account while another action runs; one covered
      /// only by a consent given with the manager's authority.
      ///
      /// Answered from memory, but for one case: an action the manager
      /// approved, where the owner row was not read, reads it here, once,
      /// to know whether the account has an owner. An auth service calls
      /// [requireOwnerAuthority] in the actions that change an account's
      /// settings with it.
      bool authorizedAsOwner(psibase::AccountNumber account);

      /// Returns true if running a transaction
      bool isTransaction() const;

      /// Get the current block header
      psibase::BlockHeader currentBlock() const;

      /// Get the head block header
      ///
      /// This is *not* the currently executing block.
      /// See [currentBlock].
      psibase::BlockHeader headBlock() const;

      /// Returns the tapos `refBlockIndex` and `refBlockSuffix`
      /// for the head block.
      std::pair<uint8_t, uint32_t> headTapos();

      struct Events
      {
         struct History
         {
            /// Emitted at the start of each block
            void blockStart(psibase::BlockNum blockNum, psibase::BlockTime blockTime) {}
            /// A transaction was applied (gofractally/psibase#2311): to
            /// the accounts its top-level actions were sent as (at most
            /// the first 64 distinct ones) and nobody else. Whoever signs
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
                method(execTrx, transaction, speculative),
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
                method(runAsAuthorized, action, authorizers),
                method(checkFirstAuth, id, transaction),
                method(resMonitoring, enable),
                method(isResMonitoring),
                method(systemWrite, enable),
                method(setWork, work),
                method(getTransaction),
                method(authorizedAsOwner, account),
                method(isTransaction),
                method(currentBlock),
                method(headBlock),
                method(headTapos)
                //
   )

   PSIBASE_REFLECT_TABLES(Transact, Transact::Tables)

   /// For an auth service, in an action that changes the settings an
   /// account has with it (a key, a threshold, a member): aborts unless
   /// the action, sent by the account to this service, runs under the
   /// authority of the account's OWNER ([Transact::authorizedAsOwner]).
   ///
   /// [Transact] sends an action of an account to its MANAGER's service to
   /// the owner by itself. It does not for an action sent to the OWNER's
   /// service where that is another one: the manager is asked first, and
   /// may say yes. This call is what stops the manager's authority from
   /// changing the owner's settings, in whichever slot the service sits.
   /// One call of [Transact]; a database read only for an action the
   /// manager approved.
   inline void requireOwnerAuthority()
   {
      auto account = psibase::getSender();
      if (!psibase::to<Transact>().authorizedAsOwner(account))
         psibase::abortMessage("this action needs the authority of the owner of " +
                               account.str());
   }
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
      if (stat && stat->head)
      {
         auto update = [&](uint8_t i)
         {
            auto& suffix = summary->blockSuffixes[i];
            memcpy(&suffix,
                   stat->head->blockId.data() + stat->head->blockId.size() - sizeof(suffix),
                   sizeof(suffix));
         };
         update(stat->head->header.blockNum & 0x7f);
         if (!(stat->head->header.blockNum & 0x1fff))
            update((stat->head->header.blockNum >> 13) | 0x80);
      }
      if (stat)
      {
         summary->blockNum = stat->current.blockNum;
      }
      return *summary;
   }  // getBlockSummary()

   // Return tapos information for the head block
   inline std::pair<uint8_t, uint32_t> headTapos()
   {
      auto& stat = getOptionalStatus();
      if (stat && stat->head)
      {
         auto&   summary = getBlockSummary();
         uint8_t index   = stat->head->header.blockNum & 0x7f;
         auto    suffix  = summary.blockSuffixes[index];
         return {index, suffix};
      }
      else
         return {0, 0};  // Usable for transactions in the genesis block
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
}  // namespace SystemService
