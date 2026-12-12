#pragma once

#include <algorithm>
#include <array>
#include <cstring>
#include <span>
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

   // THE TRANSACTIONS IN THE CHAIN THAT HAVE NOT EXPIRED, kept so that none
   // is applied twice (gofractally/psibase#2475).
   //
   // AN ENTRY is the FIRST 48 BITS of a transaction's id
   // (`IncludedTrx::idBytes`, 6 bytes). A ROW is a sorted list of entries:
   // 18 bytes of the packed record (the length of its fixed part, 4; the
   // expiration, 8; the row's number within its second, 2; the place of
   // the list, 4) and then the entries, in ascending order, with nothing
   // between them and no count.
   //
   // THE ROWS OF A SECOND OF EXPIRATION. The key is (expiration, row):
   //
   //   row 0, the FIRST ROW: the first `firstRowIds` (128) transactions
   //          applied with that expiration. 18 + 6 * 128 = 786 bytes at
   //          the most. A second with no more transactions than that has
   //          this row alone.
   //   row 1 + b, an OVERFLOW ROW: the transactions applied after the
   //          first row was full whose id begins with the byte b. At most
   //          `overflowRowIds` (512) entries, 18 + 6 * 512 = 3,090 bytes.
   //
   // An overflow row exists only in a second whose first row holds
   // `firstRowIds` entries, and a first row never shrinks: so a first row
   // with fewer entries says, by itself, that the second has no other row.
   //
   // WHY THESE BOUNDS. 128: a second of a busy chain (a block is a second;
   // a transaction names its expiration to the second) seldom has more, so
   // the common case is one small row. 512: a block holds 4 MiB of
   // transactions, of 100 bytes or more each, so under 41,943 of them; if
   // all of them name one second, an overflow row gets (41,943 - 128) / 256
   // = 164 entries on average, the ids being hashes (a standard deviation
   // of 13), and 512 is 27 deviations above that. A second holds 128 + 256
   // * 512 = 131,200 transactions at the most. Whoever fills one overflow
   // row on purpose (512 applied transactions whose ids begin alike) has
   // refused, for that one second, the transactions whose ids begin with
   // that byte: one in 256, each of which is sent again with another
   // expiration.
   //
   // CHECK AND RECORD, before anything of the transaction runs
   // (`recordIncluded` in Transact.cpp): read the first row and search it;
   // only if it is full, read the one overflow row of the id's first byte
   // and search that; then write ONE row, the one the entry belongs in,
   // with the entry in its place. So a transaction reads at most two rows
   // and writes one, 3,090 bytes each at the most, however many
   // transactions name its second. The search and the insertion are on the
   // row's bytes as they are stored: no list is unpacked.
   //
   // REFUSALS, each before any action of the transaction has run:
   //   `duplicateText`     the entry is there;
   //   `secondFullText`    the row the entry belongs in is full, or would
   //                       be larger than the chain's largest value
   //                       (`ConfigRow::maxValueSize`, read each time). On
   //                       a chain whose largest value is under 786 bytes
   //                       the first row cannot fill, so that chain has no
   //                       overflow rows and a second holds what fits in
   //                       one row.
   //
   // THE SAME TRANSACTION ALWAYS GIVES THE SAME ENTRY IN THE SAME ROW, so a
   // transaction is never applied twice. Two DIFFERENT transactions of one
   // second whose ids begin with the same 48 bits are one entry: the second
   // of them is refused with `duplicateText`, and its sender sends it again
   // with another expiration (see `idBytes` for how often).
   //
   // WHAT IT COSTS THE STATE. Stored: 6 bytes for a transaction until its
   // second has passed, and a key (21 bytes) and 18 bytes for each row.
   // Counted (the node counts a row as 128 + max(key + value, 128) bytes,
   // and a rewrite by what the row grew, doc/consensus/storage-billing.md):
   // a transaction that begins a row is counted 256; the next ones of that
   // row 0, until key and value together pass 128 bytes (the 15th entry);
   // from there 6 each. It is the system's own write (a span of
   // `SystemStorage`): it goes on the capacity curve and nobody is charged.
   //
   // REMOVAL is the block's start alone: every row of every second that
   // has passed (see Transact::startBlock for its bound). Nothing is
   // removed by a transaction.
   struct IncludedTrx
   {
      /// THE WIDTH OF AN ENTRY: the first 48 bits of a transaction's id.
      /// 48 bits refuses a different transaction about once in 280 billion
      /// at 1,000 a second (32 would be 1 in 4 million, each a second key
      /// touch for a person).
      static constexpr std::size_t idBytes = 6;
      /// A transaction's entry: the first `idBytes` bytes of its id. Entries
      /// are in the order of those bytes.
      using Entry = std::array<std::uint8_t, idBytes>;
      /// A row's number within its second
      using Row = std::uint16_t;

      /// The first row of a second
      static constexpr Row firstRow = 0;
      /// The most entries of a first row
      static constexpr std::size_t firstRowIds = 128;
      /// The most entries of an overflow row
      static constexpr std::size_t overflowRowIds = 512;

      /// The refusal of a transaction whose entry is there
      static constexpr const char* duplicateText =
          "duplicate transaction: one with this expiration and the same first 48 bits of its id "
          "was already applied";
      /// The refusal of a transaction whose row cannot take its entry
      static constexpr const char* secondFullText =
          "too many transactions with this expiration: send it with another expiration";

      psibase::TimePointSec expiration;
      Row                   row = firstRow;
      std::vector<Entry>    ids;

      static Entry entry(const psibase::Checksum256& id)
      {
         Entry result;
         std::copy_n(id.begin(), idBytes, result.begin());
         return result;
      }
      /// The overflow row of a transaction
      static Row overflowRow(const psibase::Checksum256& id)
      {
         return static_cast<Row>(1 + static_cast<std::uint8_t>(id[0]));
      }
      /// The most entries of that row
      static constexpr std::size_t maxIds(Row row)
      {
         return row == firstRow ? firstRowIds : overflowRowIds;
      }

      /// Where an entry is, or belongs, in a packed list
      struct Place
      {
         std::size_t count;  // entries in the list
         std::size_t index;  // the entry's place
         bool        found;  // it is there
      };
      /// Searches a list as it is stored: `list` is the bytes of the
      /// entries, `idBytes` each, in order.
      static Place find(std::span<const char> list, const Entry& value)
      {
         std::size_t count = list.size() / idBytes;
         std::size_t lo    = 0;
         std::size_t hi    = count;
         while (lo < hi)
         {
            auto mid = lo + (hi - lo) / 2;
            if (std::memcmp(list.data() + mid * idBytes, value.data(), idBytes) < 0)
               lo = mid + 1;
            else
               hi = mid;
         }
         bool found = lo < count &&
                      std::memcmp(list.data() + lo * idBytes, value.data(), idBytes) == 0;
         return {count, lo, found};
      }
   };
   PSIO_REFLECT(IncludedTrx, expiration, row, ids)
   using IncludedTrxKey   = psibase::CompositeKey<&IncludedTrx::expiration, &IncludedTrx::row>;
   using IncludedTrxTable = psibase::Table<IncludedTrx, IncludedTrxKey{}>;
   PSIO_REFLECT_TYPENAME(IncludedTrxTable)

   /// Whether the transaction `id`, of that expiration, is in the chain and
   /// has not expired. (Also true, one time in 2^48, of another transaction
   /// of the same second: see IncludedTrx.) It reads the second's first row
   /// and, only if that row is full, the one overflow row of the id; it
   /// searches their bytes as they are stored.
   template <typename Table>
   bool isIncluded(const Table&                table,
                   psibase::TimePointSec       expiration,
                   const psibase::Checksum256& id)
   {
      auto index = table.template getIndex<0>();
      auto value = IncludedTrx::entry(id);
      auto first = index.getView(std::tuple{expiration, IncludedTrx::firstRow});
      if (!first)
         return false;
      auto place = IncludedTrx::find(psio::bytes(first->view().ids()), value);
      if (place.found)
         return true;
      if (place.count < IncludedTrx::firstRowIds)
         return false;
      auto overflow = index.getView(std::tuple{expiration, IncludedTrx::overflowRow(id)});
      return overflow && IncludedTrx::find(psio::bytes(overflow->view().ids()), value).found;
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
   /// services, checks TAPoS, detects duplicate transactions, and
   /// checks authorizations using [SystemService::AuthInterface].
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
                                            IncludedTrxTable,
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

      /// Sets the fixed bytes billed for each stored row
      /// (`ConfigRow::storageRowOverhead`, gofractally/psibase#2437)
      ///
      /// A row is billed as `storageRowOverhead + max(key + value,
      /// storageMinObject)`, the key with the node's prefix for the
      /// service. 128 unless set; from 0 to `ConfigRow::storageCostCeiling`
      /// (65536), which the node enforces whoever writes the row. A row is
      /// charged at the values in force when it is written and refunded at
      /// those in force when it is removed, so a change shifts what
      /// existing rows are refunded and how full the capacity curve reads:
      /// a deliberate act. This is a consensus rule; the new value applies
      /// from the next transaction.
      void setStorageRowOverhead(uint32_t bytes);

      /// Sets the least a row's key and value are billed as
      /// (`ConfigRow::storageMinObject`). As setStorageRowOverhead.
      void setStorageMinObject(uint32_t bytes);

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
                method(setStorageRowOverhead, bytes),
                method(setStorageMinObject, bytes),
                method(addCallback, type, objective, action),
                method(removeCallback, type, objective, action),
                method(regEvIdx, service),
                method(runAs, action, allowedActions),
                method(isAuth, actions, authorizers),
                method(checkFirstAuth, id, transaction),
                method(resMonitoring, enable),
                method(isResMonitoring),
                method(systemWrite, enable),
                method(setWork, work),
                method(getTransaction),
                method(isTransaction),
                method(currentBlock),
                method(headBlock),
                method(headTapos)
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
