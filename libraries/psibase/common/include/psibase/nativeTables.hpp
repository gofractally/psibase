#pragma once

#include <psibase/SnapshotHeader.hpp>
#include <psibase/SocketInfo.hpp>
#include <psibase/Table.hpp>
#include <psibase/storedCode.hpp>
#include <psibase/block.hpp>
#include <psibase/claims.hpp>
#include <psibase/db.hpp>
#include <psibase/usage.hpp>

#include <cstring>
#include <optional>
#include <span>
#include <string_view>
#include <vector>

namespace psibase
{
   using NativeTableNum = uint16_t;

   static constexpr NativeTableNum statusTable     = 1;  // objective
   static constexpr NativeTableNum codeTable       = 2;  // both
   static constexpr NativeTableNum codeByHashTable = 3;  // both
   // static constexpr NativeTableNum databaseStatusTable        = 4;   // objective, removed
   static constexpr NativeTableNum transactionWasmConfigTable = 5;   // objective
   static constexpr NativeTableNum proofWasmConfigTable       = 6;   // Also for first auth
   static constexpr NativeTableNum configTable                = 7;   // both
   static constexpr NativeTableNum notifyTable                = 8;   // both
   static constexpr NativeTableNum blockDataTable             = 9;   // subjective
   static constexpr NativeTableNum consensusChangeTable       = 10;  // subjective
   static constexpr NativeTableNum snapshotTable              = 11;  // subjective
   static constexpr NativeTableNum scheduledSnapshotTable     = 12;  // both
   static constexpr NativeTableNum logTruncateTable           = 13;  // subjective
   static constexpr NativeTableNum socketTable                = 14;  // subjective
   static constexpr NativeTableNum runTable                   = 15;  // subjective
   static constexpr NativeTableNum envTable                   = 16;  // subjective
   static constexpr NativeTableNum hostConfigTable            = 17;  // subjective
   static constexpr NativeTableNum pendingShutdownTable       = 18;  // subjective
   static constexpr NativeTableNum timerTable                 = 19;  // subjective
   static constexpr NativeTableNum usageTable                 = 20;  // subjective
   static constexpr NativeTableNum usageConfigTable           = 21;  // subjective
   static constexpr NativeTableNum socketIdentityTable        = 22;  // subjective
   static constexpr NativeTableNum runOriginTable             = 23;  // subjective
   // The settings of index requests (indexRequests.hpp, IndexConfigRow)
   static constexpr NativeTableNum indexConfigTable = 24;  // objective
   static constexpr NativeTableNum deltaCommitTable = 25;  // objective
   static constexpr NativeTableNum deltaAttestTable = 26;  // objective
   static constexpr NativeTableNum adminSocketTable = 27;  // subjective
   // The node's own record of the node-local packages it installed from
   // its package directory (rust/psibase native_tables.rs, LocalBuildRow).
   // No service reads or writes it.
   static constexpr NativeTableNum localBuildTable = 28;  // subjective
   // Whether the node hands marked UI events to x-notify (MarkedOutletRow)
   static constexpr NativeTableNum markedOutletTable = 29;  // subjective
   // The record of recent blocks (RecentBlockRow): the node's alone
   static constexpr NativeTableNum recentBlockTable = 30;  // objective
   // 31 is the number of no table: no code is bound to a name shorter
   // than its hash (doc/consensus/claims-build.md, H.4).
   // The claim gas record (ClaimGasRow): one row, which a service writes
   static constexpr NativeTableNum claimGasTable = 32;  // objective
   // Of the last block that had merkle events: its event root
   // (EventRootRow, index 0) and, from the end of the block after it, both
   // its roots (ProvenRootsRow, index 1). One row each, the node's alone
   static constexpr NativeTableNum eventRootTable = 33;  // objective
   // The further code entries of accounts (CodeEntriesRow): a service
   // writes the rows, and the node holds each to its canonical form
   static constexpr NativeTableNum codeEntryTable = 34;  // objective

   static constexpr uint8_t nativeTablePrimaryIndex = 0;

   using KeyPrefixType = std::tuple<std::uint16_t, std::uint8_t>;
   auto statusKey() -> KeyPrefixType;
   struct StatusRow
   {
      Checksum256              chainId;
      BlockHeader              current;
      std::optional<BlockInfo> head;
      JointConsensus           consensus;
      // The chain's debug status, the node's copy of the genesis record's
      // (GenesisActionData::debug). Absent is false: the node writes it
      // only when it is set, so the row of a chain that is not a debug
      // chain has the bytes it had without the member. A write that
      // changes it is refused.
      std::optional<bool> debug;

      // Whether this is a debug chain: its services may import
      // writeConsole.
      bool isDebug() const { return debug.value_or(false); }

      static constexpr auto db = psibase::DbId::native;
      static auto           key() -> KeyPrefixType;
      PSIO_REFLECT(StatusRow, chainId, current, head, consensus, debug)
   };
   using StatusTable = Table<StatusRow, SingletonKey{}>;

   // What a stored row is counted as (gofractally/psibase#2509,
   // doc/consensus/storage-billing.md): with n = keySize + valueSize,
   //
   //   n + 12 + floor(n * n / 256)    for n <= 178
   //   n + 136                        for n >= 179
   //
   // which is n + min(136, 12 + floor(n * n / 256)) without the square of
   // a large n. keySize is the size of the WHOLE stored key: what a
   // service passes with the prefix of the handle it writes through,
   // which for a table of a service is the service's account and the
   // table's number.
   //
   // This is the one function: the node calls it for every write it
   // counts (kvPut, kvRemove), and a service that wants to know what a
   // row will be counted as calls it too. A new row adds
   // storageCost(new), a row that is replaced the difference of the two,
   // a row that is removed takes off storageCost(old). The three integers
   // are fixed in code: no row of a chain holds them and no action
   // changes them. (The twin is psibase::storage_cost,
   // rust/psibase/src/native_tables.rs.)
   //
   // A sum that does not fit 64 bits stays at 2^64 - 1, for the two sizes
   // and for n + 136. No write reaches that: the node refuses a key over
   // maxKeySize (at most 128) and a value over maxValueSize (at most
   // 15 MiB) before it counts.
   inline constexpr uint64_t storageCostBase    = 12;
   inline constexpr uint64_t storageCostDivisor = 256;
   inline constexpr uint64_t storageCostCap     = 136;
   // The last n of the curve: the largest for which
   // storageCostBase + n * n / storageCostDivisor is under storageCostCap.
   // It follows from the three, and is held to them here.
   inline constexpr uint64_t storageCostLastOfCurve = 178;
   static_assert(storageCostBase +
                     storageCostLastOfCurve * storageCostLastOfCurve / storageCostDivisor <
                 storageCostCap);
   static_assert(storageCostBase + (storageCostLastOfCurve + 1) * (storageCostLastOfCurve + 1) /
                                       storageCostDivisor >=
                 storageCostCap);
   constexpr uint64_t storageCost(uint64_t keySize, uint64_t valueSize)
   {
      constexpr uint64_t most = ~uint64_t{0};
      const uint64_t     n    = keySize > most - valueSize ? most : keySize + valueSize;
      if (n <= storageCostLastOfCurve)
         return n + storageCostBase + n * n / storageCostDivisor;
      return n > most - storageCostCap ? most : n + storageCostCap;
   }

   struct ConfigRow
   {
      uint32_t maxKeySize   = 128;
      uint32_t maxValueSize = 8 << 20;
      // The most bytes of transactions a block may hold: each transaction's
      // packed size plus its proofs. A block with a single transaction is
      // exempt, so one large transaction can always be included; the genesis
      // block is exempt too. Without this, how much a block holds would depend
      // on how fast its producer executes, and a block too large to send to
      // peers could be produced.
      uint32_t maxBlockSize = 4 << 20;
      // Events (gofractally/psibase#2311): the most a block may emit of
      // each kind. A transaction that would take a block over one of them
      // does not fit in the block. These are consensus rules although the
      // events are not: every node counts, whether or not it keeps them, so
      // that all agree on which transactions a block may hold. There is no
      // limit in bytes to set: one event is at most maxUiEventSize
      // (UiEvent.hpp), so a block's events are at most that times these.
      //
      // Every movement a service records is a history event, several to a
      // transaction (its own, the resource service's, the notice that it
      // was applied), so the history limit is what bounds how many
      // transactions a block holds: it is the larger by far. UI events only
      // keep open pages current.
      uint32_t maxUiEvents      = 8192;
      uint32_t maxHistoryEvents = 57344;
      // Calls between services (gofractally/psibase#2409). Both are counted
      // in one top-level execution: a transaction, and equally a callback,
      // a verification, a query or a trial run, which all run through the
      // same code.
      //
      // Both are optional members at the end of the row, which is how the
      // encoding takes a member a stored row may not have: absent means
      // the default, a row stored before they existed reads as one that
      // says nothing about them, and a row that sets neither is the bytes
      // it always was. Read them through callDepthLimit() and
      // servicesLimit().
      //
      // maxCallDepth: how many calls may be open below the action the node
      // started, one inside another (a service calling a service, itself
      // included). It is
      // the depth of the chain, not the number of calls. The call that
      // would be one deeper fails in its caller ("call depth exceeded: at
      // most N nested calls"). A trace nests one ActionTrace for each open
      // call, so this bounds the trace too: it may not be set above
      // callDepthCeiling, the deepest whose trace still has an encoding.
      static constexpr uint32_t callDepthCeiling = 14;
      // The least it may be: what the transaction that sets it again
      // needs, so that no row the node accepts leaves the chain unable to
      // change it (callLimitsError). Measured when a write was billed by
      // calls the node made (three more levels below the setter's depth of
      // 2, plus 3 to spare); a write costs no depth any more
      // (gofractally/psibase#2437), so the number is more than is needed.
      static constexpr uint32_t callDepthFloor = 8;
      std::optional<uint32_t>   maxCallDepth;
      uint32_t callDepthLimit() const { return maxCallDepth.value_or(callDepthCeiling); }
      // maxServicesPerTransaction: how many distinct services a
      // transaction may call. What is counted, where it is checked, and
      // which executions other than a transaction have a count of their
      // own, is defined in doc/consensus/service-count.md, not by anything
      // a node keeps (instances, memories).
      // The most it may be. A node must be able to honour every value
      // it accepts into chain state: each service that runs reserves
      // address space for its linear memory, and what every execution
      // context of a node can reserve at once has to fit the address
      // space of the process (WasmConfigRow::executionMemorySlots has
      // the arithmetic; doc/consensus/service-count.md, "The ceilings").
      // It is also the limit of the node's own transaction at the start
      // of a block, which no setting may be able to stop.
      static constexpr uint32_t servicesPerTransactionCeiling = 64;
      static constexpr uint32_t defaultServicesPerTransaction = 32;
      // The same transaction calls 10 names with billing on; plus 6 to
      // spare (doc/consensus/service-count.md, "The floor, and objective
      // callbacks").
      static constexpr uint32_t servicesPerTransactionFloor = 16;
      std::optional<uint32_t>   maxServicesPerTransaction;
      uint32_t                  servicesLimit() const
      {
         return maxServicesPerTransaction.value_or(defaultServicesPerTransaction);
      }

      // maxServicesPerTransaction is the LAST member. The two that
      // followed it under gofractally/psibase#2437 (storageRowOverhead,
      // storageMinObject) are gone with #2509: what a row is counted as
      // is psibase::storageCost above, and no row holds a number of it.
      // A row that still carries one of them has a member this row does
      // not have. Nothing converts it: the node refuses it where a row is
      // written ("ConfigRow has invalid format": a service's kvPut, a row
      // of a state delta), and where one is already in the store it is
      // read with that member skipped. No chain made under this rule has
      // such a row (doc/consensus/storage-billing.md, "What is gone").

      // Why the two limits on calls are not ones a chain may have, or
      // nullptr: checked by the node whenever the row is written, whoever
      // writes it. (The twin is ConfigRow::call_limits_error.)
      constexpr const char* callLimitsError() const
      {
         if (callDepthLimit() < callDepthFloor)
            return "maxCallDepth too small for the transaction that sets it";
         if (callDepthLimit() > callDepthCeiling)
            return "maxCallDepth too big for a trace to be encoded";
         if (servicesLimit() < servicesPerTransactionFloor)
            return "maxServicesPerTransaction too small for the transaction that sets it";
         if (servicesLimit() > servicesPerTransactionCeiling)
            return "maxServicesPerTransaction too big";
         return nullptr;
      }

      static constexpr auto db = psibase::DbId::native;

      static auto key() -> KeyPrefixType;
      PSIO_REFLECT(ConfigRow,
                   maxKeySize,
                   maxValueSize,
                   maxBlockSize,
                   maxUiEvents,
                   maxHistoryEvents,
                   maxCallDepth,
                   maxServicesPerTransaction)
   };
   using ConfigTable = Table<ConfigRow, SingletonKey{}>;

   struct WasmConfigRow
   {
      // How many services an execution other than a transaction may call
      // (doc/consensus/service-count.md): in the proof configuration, the
      // limit of one proof's verification, which is consensus; in the
      // transaction configuration, the node's bound for what is not
      // consensus (queries, node-local callbacks and runs, and the calls
      // in another run mode inside a transaction). A transaction's own
      // limit is ConfigRow::maxServicesPerTransaction. A node's pool of
      // memories has room for both at their largest
      // (executionMemorySlots), so this is never what a transaction
      // within its limit reaches.
      uint32_t  numExecutionMemories = 32;
      VMOptions vmOptions;
      // The range numExecutionMemories may have, checked by the node
      // whenever the row is written, whoever writes it (the twin is
      // WasmConfigRow::execution_memories_error). At least one service
      // must be able to run; and no more than every node can honour.
      static constexpr uint32_t minExecutionMemories = 1;
      static constexpr uint32_t maxExecutionMemories = 64;
      constexpr const char*     executionMemoriesError() const
      {
         if (numExecutionMemories < minExecutionMemories)
            return "numExecutionMemories too small for a service to run";
         if (numExecutionMemories > maxExecutionMemories)
            return "numExecutionMemories too big";
         return nullptr;
      }
      // The services one execution context can have running at once: an
      // execution's own (at most ConfigRow::servicesPerTransactionCeiling,
      // or maxExecutionMemories where the limit is this row's) and those
      // of calls in another run mode inside it (at most
      // maxExecutionMemories). A node's pool has this many slots, made
      // once for each context and never resized.
      static constexpr uint32_t executionMemorySlots =
          ConfigRow::servicesPerTransactionCeiling + maxExecutionMemories;
      // What a node must be able to reserve, at the worst, for all of
      // them: a slot in use reserves at most 8 GiB of address space and
      // two guard pages (the psizam engines: twice the 4 GiB a wasm32
      // memory can address, so that no access can pass the guard; the
      // wasmtime engine reserves 4 GiB and 64 MiB of guards), in each of
      // at most 64 contexts (the sessions of the store: every thread
      // that executes holds one). That is 64 TiB of the 128 TiB a
      // process can address with 47 bits, beside the 32 TiB the store
      // reserves and the 4 TiB of the wasmtime engine's instance pools:
      // 28 TiB to spare.
      static constexpr uint64_t slotReservationBytes = (uint64_t{8} << 30) + (uint64_t{1} << 20);
      static constexpr uint64_t executionContexts    = 64;
      static constexpr uint64_t addressSpaceBytes    = uint64_t{1} << 47;
      static constexpr uint64_t storeReservationBytes = uint64_t{32} << 40;
      static constexpr uint64_t enginePoolBytes       = uint64_t{5} << 40;
      static_assert(executionMemorySlots * slotReservationBytes * executionContexts +
                            storeReservationBytes + enginePoolBytes <=
                        addressSpaceBytes - (uint64_t{24} << 40),
                    "the execution memories a node accepts must fit its address space");
      // The pages of memory the limits for proofs allow where a chain has
      // written none (doc/consensus/claims-build.md, 4.1, "Memory", "The
      // limits for proofs"): 512 KiB for the instance of a claim's code.
      // The twin is WasmConfigRow::DEFAULT_PROOF_PAGES.
      static constexpr uint32_t defaultProofPages = 8;
      // THE LIMITS OF `table` WHERE A CHAIN HOLDS NO ROW OF IT, and what
      // Transact writes where a chain's boot ends: for the limits for
      // transactions the member initializers; for the limits for proofs
      // the same but for the pages of memory. The default is of the TABLE
      // and outside the members: the struct is one for both tables, and
      // what a block's header says of the limits has the same members, so
      // the initializers stay. The twin is WasmConfigRow::default_for.
      //
      // Transact asks it where a chain's boot ends. The native node
      // program's own readers of a missing row of limits for proofs
      // (BlockContext.cpp, TransactionContext.cpp) do not ask it yet: they
      // take the member initializers, 512 pages.
      static WasmConfigRow defaultFor(NativeTableNum table)
      {
         WasmConfigRow row;
         if (table == proofWasmConfigTable)
            row.vmOptions.max_pages = defaultProofPages;
         return row;
      }
      // A node-side constant, intentionally not serialized: the row is
      // written from the block header's wasm config (BlockHeaderWasmConfig),
      // which does not carry it. Making it configurable means adding it to
      // both, as an appended optional member.
      uint32_t maxHandles = 64;

      static constexpr auto db = psibase::DbId::native;

      static auto key(NativeTableNum TableNum) -> KeyPrefixType;
      PSIO_REFLECT(WasmConfigRow, numExecutionMemories, vmOptions)
   };
   using WasmConfigTable = Table<WasmConfigRow, SingletonKey{}>;

   // Execution policy versions: CodeRow::vmVersion. A service keeps the
   // version it was deployed under until it is next deployed, so a chain can
   // adopt a new policy without changing what existing code computes.
   //
   // The two differ only in relaxed SIMD multiply-add: strict rounds the
   // product and the sum separately (the WebAssembly deterministic profile);
   // performance rounds once (fused). Both are deterministic on every engine.
   inline constexpr std::uint8_t vmVersionStrict      = 0;
   inline constexpr std::uint8_t vmVersionPerformance = 1;
   // What genesis services get, and what SetCode stamps on a deployment that
   // does not ask for a version, unless the chain has chosen otherwise.
   inline constexpr std::uint8_t defaultVmVersion = vmVersionPerformance;

   using CodeKeyType = std::tuple<std::uint16_t, std::uint8_t, AccountNumber>;
   auto codePrefix() -> KeyPrefixType;
   auto codeKey(AccountNumber codeNum) -> CodeKeyType;
   struct CodeRow
   {
      // Constants for flags
      static constexpr uint64_t isPrivileged  = uint64_t(1) << 0;
      static constexpr uint64_t isVerify      = uint64_t(1) << 1;
      // The service may be named in the call that changes the run mode
      // (CallFlags::runModeRpc, which is subjective mode, and
      // CallFlags::runModeCallback). Such a call is refused unless the row
      // of the service it names allows the mode asked for, whoever makes
      // it (gofractally/psibase#2416). That call is all the flags gate: a
      // plain call made from inside it stays in the run mode, and the
      // service it reaches runs in that mode whatever its flags.
      // Provisional: the intent is that wasm chooses no run mode at all.
      // The bits are the ones the run mode of a service had when it was a
      // property of the service.
      static constexpr uint64_t allowSubjectiveMode = uint64_t(1) << 2;
      static constexpr uint64_t allowCallbackMode   = uint64_t(1) << 3;
      // An index service that cannot fail: its events are indexed on index
      // thread 1 (cannotFailIndexThread), state no gas, and are never in a
      // block's record of failed events
      // (rust/node/psinode-native/INDEX-THREADS.md, "The cannot-fail thread").
      static constexpr uint64_t indexCannotFail = uint64_t(1) << 4;
      static constexpr uint64_t isReplacement = uint64_t(1) << 32;

      // The flags a service's code runs with are its row's and one of
      // these (ExecutionContext, getCode). indexCannotFail is in neither:
      // no running code is told it cannot fail. The node reads that bit
      // from the row in native, in the state of the parent block.
      static constexpr auto chainServiceFlags =
          isPrivileged | isVerify | allowSubjectiveMode | allowCallbackMode;
      static constexpr auto localServiceFlags = isPrivileged | isReplacement;
      static constexpr auto allFlags          = chainServiceFlags | localServiceFlags;

      AccountNumber codeNum;
      uint64_t      flags = 0;  // Constants above

      Checksum256 codeHash  = {};
      uint8_t     vmType    = 0;
      uint8_t     vmVersion = 0;

      static constexpr auto db = psibase::DbId::native;
      auto                  key() const -> CodeKeyType;
      PSIO_REFLECT(CodeRow, codeNum, flags, codeHash, vmType, vmVersion)
   };
   using CodeTable = Table<CodeRow, &CodeRow::codeNum>;

   /// One further code entry of an account: something of the kind `kind`
   /// whose hash is `hash`. Kind 0 is no entry's kind: it stands for the
   /// account's own program, which is in its code row (CodeRow). The node
   /// gives no kind any meaning: it stores the hashes and never opens,
   /// runs or judges what they name. (The kind of the folder of an
   /// account's pages is site_files::siteKind, siteFiles.hpp.)
   ///
   /// AN ENTRY PACKS TO AT MOST 255 BYTES, now and with whatever members
   /// follow these: that is stated here (the cap), not left to follow from
   /// the members, because it is what makes the size before each entry's
   /// fixed part ONE byte. An entry is 34 bytes today (that byte, the
   /// kind, the hash). Only a change of the stated cap itself to more
   /// than 255 widens that size, and that changes every stored row: a
   /// hard fork. The twin of CodeEntry in
   /// rust/psibase/src/native_tables.rs, which states the same cap.
   struct CodeEntry
   {
      std::uint8_t kind = 0;
      Checksum256  hash = {};

      PSIO_REFLECT(CodeEntry, kind, hash, maxDynamicData(255))
      friend bool operator==(const CodeEntry&, const CodeEntry&) = default;
   };

   /// Why bytes under a key are not a row of codeEntryTable
   /// (codeEntriesRowRefusal): one rule each, in THE ORDER THEY ARE LOOKED
   /// AT, which decides the answer for bytes that break more than one:
   /// the format; the key; the account; that there is an entry; and then
   /// ENTRY BY ENTRY, in the row's order, of each entry its kind 0, its
   /// hash of zeros, and its kind against the entry's before it. The twin
   /// of NotCodeEntries in rust/psibase/src/native_tables.rs.
   enum class NotCodeEntries
   {
      /// The bytes are not exactly the packing of a row: they do not read
      /// as one, or they hold a byte that packing the row would not write.
      format,
      /// The key is not the key of the row's account.
      key,
      /// The row is of an account whose primary is 0, which is no account:
      /// account 0, or one of the numbers 1 to 255.
      noAccount,
      /// The row has no entry: an account with no entry has no row.
      noEntry,
      /// An entry has kind 0.
      kindZero,
      /// An entry's hash is 32 zero bytes.
      zeroHash,
      /// An entry's kind is not above the kind of the entry before it.
      kindsNotRising,
   };

   /// The text a node refuses with: the words of the Rust node, which
   /// doc/consensus/vectors/code-entries.json states (`refusals`)
   constexpr std::string_view to_string(NotCodeEntries refusal)
   {
      switch (refusal)
      {
         case NotCodeEntries::format:
            return "CodeEntriesRow has invalid format";
         case NotCodeEntries::key:
            return "CodeEntriesRow has incorrect key";
         case NotCodeEntries::noAccount:
            return "CodeEntriesRow is of an account whose primary is 0, which is no account";
         case NotCodeEntries::noEntry:
            return "CodeEntriesRow has no entry: an account with no entry has no row";
         case NotCodeEntries::kindZero:
            return "CodeEntriesRow has an entry of kind 0: an account's own program is in its "
                   "code row";
         case NotCodeEntries::zeroHash:
            return "CodeEntriesRow has an entry whose hash is all zeros";
         case NotCodeEntries::kindsNotRising:
            return "CodeEntriesRow's kinds do not strictly rise";
      }
      return {};
   }

   using CodeEntriesKeyType = std::tuple<std::uint16_t, std::uint8_t, AccountNumber>;
   auto codeEntriesKey(AccountNumber account) -> CodeEntriesKeyType;

   /// The further code entries of one account (gofractally/psibase#3374):
   /// one row of the `native` database, table codeEntryTable (34), key
   /// codeEntriesKey, beside the account's code row. Written by a service
   /// with a write handle to `native` (`setcode`); the node holds every
   /// put to the canonical form, whoever makes it (codeEntriesRowRefusal).
   /// An account with no entry has no row. A row of one entry packs to 54
   /// bytes and each entry more is 38 bytes more, so a row is at most
   /// maxPacked bytes.
   ///
   /// THE FORM IS OPEN AND THE CHECK IS CLOSED: the row and its entries
   /// are packed so that a later member can follow the ones here, and the
   /// check refuses a row that carries a member this node does not know,
   /// so a later member is a change of the rule made on purpose, never
   /// bytes that pass. The twin of CodeEntriesRow in
   /// rust/psibase/src/native_tables.rs.
   struct CodeEntriesRow
   {
      AccountNumber          account;
      std::vector<CodeEntry> entries;

      /// The most bytes a row in canonical form packs to: 16 bytes and 38
      /// for each of 255 entries, one of every kind there is.
      static constexpr std::size_t maxPacked = 16 + 38 * 255;

      static constexpr auto db = psibase::DbId::native;
      auto                  key() const -> CodeEntriesKeyType;
      PSIO_REFLECT(CodeEntriesRow, account, entries)
      friend bool operator==(const CodeEntriesRow&, const CodeEntriesRow&) = default;
   };

   /// THE CANONICAL FORM of a row of codeEntryTable: nothing where `value`
   /// under `key` is a row in that form, else the first rule it breaks.
   /// The one check: the node makes it at every put of a row of the table
   /// (a service's put in a block, a row in a state delta), and the tests
   /// call it. The twin of CodeEntriesRow::canonical in
   /// rust/psibase/src/native_tables.rs, rule for rule and in its order:
   ///
   /// 1. `value` is exactly the packing of a row (isExactPssz): nothing
   ///    the type does not have, and no byte too many. Bytes longer than
   ///    the longest row (CodeEntriesRow::maxPacked) are not looked into:
   ///    they are refused for their format before anything is read.
   /// 2. `key` is the key of the row's account (codeEntriesKey).
   /// 3. The account's primary is not 0 (AccountNumber::base: the number
   ///    with its last byte made zero). An account whose primary is 0 is
   ///    no account, and it has no row: account 0 and the numbers 1 to
   ///    255, which would be its numbered accounts.
   /// 4. The row has at least one entry. An account with no entry has no
   ///    row: whoever removes the last entry removes the row.
   /// 5. No entry has kind 0, and none a hash of 32 zero bytes.
   /// 6. The kinds strictly rise: one entry a kind, in one order.
   ///
   /// So a row has at most 255 entries, and an account's entries have
   /// exactly one row of bytes.
   std::optional<NotCodeEntries> codeEntriesRowRefusal(std::span<const char> key,
                                                       std::span<const char> value);

   using CodeByHashKeyType =
       std::tuple<std::uint16_t, std::uint8_t, Checksum256, std::uint8_t, std::uint8_t>;
   auto codeByHashKey(const Checksum256& codeHash, uint8_t vmType, uint8_t vmVersion)
       -> CodeByHashKeyType;

   /// Where code is stored, under its hash: services that run the same
   /// code share one row (doc/consensus/claims.md, section 5).
   ///
   /// `code` is the module compressed: one complete Brotli stream.
   /// `codeHash` is the SHA-256 of those compressed bytes, and
   /// `inflatedSize` the number of bytes they inflate to. The node holds
   /// a row to all of it when the row is written.
   struct CodeByHashRow
   {
      Checksum256 codeHash  = {};
      uint8_t     vmType    = 0;
      uint8_t     vmVersion = 0;
      // What `code` inflates to, as its uploader stated it
      uint32_t    inflatedSize = 0;

      std::vector<uint8_t> code = {};  // the module, compressed

      // The code table is in native. The native code
      // verifies codeHash and the key. This prevents a poison block
      // that could happen if the key->code map doesn't match the
      // key->(jitted code) map or the key->(optimized code) map.
      static constexpr auto db = psibase::DbId::native;
      auto                  key() const -> CodeByHashKeyType;
      PSIO_REFLECT(CodeByHashRow, codeHash, vmType, vmVersion, inflatedSize, code)
   };
   using CodeByHashTable = Table<
       CodeByHashRow,
       CompositeKey<&CodeByHashRow::codeHash, &CodeByHashRow::vmType, &CodeByHashRow::vmVersion>{}>;

   auto getCodeKeys(const std::vector<BlockHeaderAuthAccount>& services)
       -> std::vector<CodeByHashKeyType>;

   // Notifications are sent by native code
   //
   // Each action is run in subjective mode and errors are ignored.
   //
   // Because it is subjective, the kinds of notifications that
   // are sent can be changed without breaking consensus.
   enum class NotifyType : std::uint32_t
   {
      // A block is produced or validated. The notification is
      // sent after the StatusRow is updated with the new head.
      acceptBlock,
      // A transaction is accepted or validated
      acceptTransaction,
      // A transaction is rejected
      rejectTransaction,
      // Returns a transaction to apply
      nextTransaction,
      // Determines which signatures (if any) have
      // already been verified.
      preverifyTransaction,
   };

   using NotifyKeyType = std::tuple<std::uint16_t, std::uint8_t, NotifyType>;
   auto notifyKey(NotifyType type) -> NotifyKeyType;
   struct NotifyRow
   {
      NotifyType          type;
      std::vector<Action> actions;

      static constexpr auto db = psibase::DbId::native;
      auto                  key() const -> NotifyKeyType;
      PSIO_REFLECT(NotifyRow, type, actions)
   };
   using NotifyTable = Table<NotifyRow, &NotifyRow::type>;

   using BlockDataKeyType = std::tuple<std::uint16_t, std::uint8_t, Checksum256>;
   auto blockDataPrefix() -> KeyPrefixType;
   auto blockDataKey(const Checksum256&) -> BlockDataKeyType;
   struct BlockDataRow
   {
      Checksum256 blockId;
      // Contains additional signatures if required by the consensus algorithm
      std::optional<std::vector<char>> auxConsensusData;

      static constexpr auto db = psibase::DbId::nativeSubjective;
      auto                  key() const -> BlockDataKeyType;
      PSIO_REFLECT(BlockDataRow, blockId, auxConsensusData);
   };
   using BlockDataTable = Table<BlockDataRow, &BlockDataRow::blockId>;

   using ConsensusChangeKeyType = std::tuple<std::uint16_t, std::uint8_t, BlockNum>;
   /// Indicates the blocks that change consensus
   auto consensusChangePrefix() -> KeyPrefixType;
   auto consensusChangeKey(BlockNum start) -> ConsensusChangeKeyType;
   struct ConsensusChangeRow
   {
      BlockNum start;
      BlockNum commit;
      BlockNum end;

      static constexpr auto db = psibase::DbId::nativeSubjective;
      auto                  key() const -> ConsensusChangeKeyType;
      PSIO_REFLECT(ConsensusChangeRow, start, commit, end);
   };
   using ConsensusChangeTable = Table<ConsensusChangeRow, &ConsensusChangeRow::start>;

   /// One change of the producers, with what proves it to someone who
   /// knows the producers before it: a row of `DbId::producerChange`, under
   /// the key `start` (a block number, as in `blockLog`). The Rust node's
   /// `ProducerChangeRecord`; rust/node/psinode-native/LIGHT-RECORDS.md.
   ///
   /// - `start`: the block whose header carries `newConsensus`. If a change
   ///   was replaced before it ended, the later block.
   /// - `end`: the first block whose `commitNum` is at least `start`.
   /// - `commit`: the block the proof says is irreversible,
   ///   `start <= commit <= end`.
   /// - the three headers, each `pssz(BlockHeader)` with `authCode` absent:
   ///   the bytes whose SHA-256, with the block number written over its
   ///   first four bytes, is the block's id.
   /// - `proofKind` `endSignature`: the outgoing set is CFT; `proof` is the
   ///   signature of the `end` block by its producer.
   /// - `proofKind` `blockConfirm`: the outgoing set is BFT; `proof` is the
   ///   `BlockConfirm` of block `commit`.
   /// The optional last part of a `ProducerChangeRecord`: the first
   /// `BlockConfirm` the node held of a block at or after `end`, which
   /// shows that block `end` itself is irreversible.
   ///
   /// - `blockNum == end`, no `headers`: `confirm` is by both sets.
   /// - `blockNum > end`: `confirm` is by the new set alone; `headers` are
   ///   blocks `end + 1` to `blockNum` in order (at most 256), each as the
   ///   record's other headers are.
   struct ProducerChangeFinality
   {
      BlockNum                       blockNum = 0;
      std::vector<std::vector<char>> headers;
      std::vector<char>              confirm;
      friend bool operator==(const ProducerChangeFinality&,
                             const ProducerChangeFinality&) = default;
      PSIO_REFLECT(ProducerChangeFinality, blockNum, headers, confirm)
   };

   struct ProducerChangeRecord
   {
      BlockNum          start  = 0;
      BlockNum          commit = 0;
      BlockNum          end    = 0;
      std::vector<char> startHeader;
      std::vector<char> commitHeader;
      std::vector<char> endHeader;
      std::uint8_t      proofKind = 0;
      std::vector<char> proof;
      // Absent until the node holds such a confirm, and on some nodes for
      // good. A record without it has the bytes it had before the member
      // existed.
      std::optional<ProducerChangeFinality> finality;

      static constexpr std::uint8_t endSignature = 0;
      // The most headers a finality part holds
      static constexpr BlockNum maxFinalityDistance = 256;
      static constexpr std::uint8_t blockConfirm = 1;
      static constexpr auto         db           = psibase::DbId::producerChange;
      friend bool operator==(const ProducerChangeRecord&, const ProducerChangeRecord&) = default;
      PSIO_REFLECT(ProducerChangeRecord,
                   start,
                   commit,
                   end,
                   startHeader,
                   commitHeader,
                   endHeader,
                   proofKind,
                   proof,
                   finality)
   };

   /// The record of a block whose header reveals a delta set: a row of
   /// `DbId::deltaReveal`, under the key `reveal` (a block number, as in
   /// `blockLog`). Rule L1 of doc/consensus/delta-set-attestation.md, and
   /// its section 10; the Rust node's `DeltaRevealRecord`. Not consensus.
   ///
   /// - `reveal`: the block whose header has `deltaSet`; `through` and
   ///   `id`: the set it names.
   /// - `headers`: the headers of the blocks `reveal` to the proven one, in
   ///   order, each `pssz(BlockHeader)` with `authCode` absent (the bytes a
   ///   block's id is the hash of); each names the id of the one before it
   ///   as `previous`. Empty until the node has the proof.
   /// - `proofKind` `none`: the node has no proof yet (or the reveal is
   ///   inside a change of the producers, of which none is kept).
   ///   `endSignature`: the producers are CFT; the last header's
   ///   `commitNum` is at least `reveal` and `proof` is that block's
   ///   signature by its producer. `blockConfirm`: the producers are BFT;
   ///   `proof` is the `BlockConfirm` of the last header's block.
   struct DeltaRevealRecord
   {
      BlockNum                       reveal  = 0;
      BlockNum                       through = 0;
      Checksum256                    id{};
      std::vector<std::vector<char>> headers;
      std::uint8_t                   proofKind = 0;
      std::vector<char>              proof;

      static constexpr std::uint8_t none         = 0;
      static constexpr std::uint8_t endSignature = 1;
      static constexpr std::uint8_t blockConfirm = 2;
      static constexpr auto         db           = psibase::DbId::deltaReveal;
      friend bool operator==(const DeltaRevealRecord&, const DeltaRevealRecord&) = default;
      PSIO_REFLECT(DeltaRevealRecord, reveal, through, id, headers, proofKind, proof)
   };

   /// What a node gives a node that joins by an attested delta set
   /// (doc/consensus/delta-set-attestation.md, section 5, steps 1 and 2):
   ///
   /// - `changes`: every header that starts, commits or ends a change of
   ///   the producers from the chain's first block to before the reveal, in
   ///   order: each a `SignedBlock` without transactions, with the block's
   ///   signature and the `BlockConfirm` the node holds for it, and with
   ///   `authCode` where the header has it (the verify services of the
   ///   producers it brings in).
   /// - `reveal`: the record of the revealing block.
   struct DeltaSetProof
   {
      std::vector<std::vector<char>> changes;
      DeltaRevealRecord              reveal;
      friend bool operator==(const DeltaSetProof&, const DeltaSetProof&) = default;
      PSIO_REFLECT(DeltaSetProof, changes, reveal)
   };

   struct SnapshotStateItem
   {
      snapshot::StateChecksum               state;
      std::vector<snapshot::StateSignature> signatures;
      PSIO_REFLECT(SnapshotStateItem, state, signatures)
   };

   using SnapshotKeyType = std::tuple<std::uint16_t, std::uint8_t, Checksum256>;
   auto snapshotPrefix() -> KeyPrefixType;
   auto snapshotKey(const Checksum256&) -> SnapshotKeyType;
   struct SnapshotRow
   {
      using Item = SnapshotStateItem;
      Checksum256         id;
      std::optional<Item> state;
      std::vector<Item>   other;

      static constexpr auto db = psibase::DbId::nativeSubjective;
      auto                  key() const -> SnapshotKeyType;
      PSIO_REFLECT(SnapshotRow, id, state, other)
   };
   using SnapshotTable = Table<SnapshotRow, &SnapshotRow::id>;

   using ScheduledSnapshotKeyType = std::tuple<std::uint16_t, std::uint8_t, BlockNum>;
   auto scheduledSnapshotKey(BlockNum num) -> ScheduledSnapshotKeyType;
   struct ScheduledSnapshotRow
   {
      BlockNum blockNum;

      static constexpr auto db = psibase::DbId::native;
      auto                  key() const -> ScheduledSnapshotKeyType;
      PSIO_REFLECT(ScheduledSnapshotRow, blockNum)
   };
   using ScheduledSnapshotTable = Table<ScheduledSnapshotRow, &ScheduledSnapshotRow::blockNum>;

   // If this row is present it indicates the height the block log starts at.
   using LogTruncateKeyType = KeyPrefixType;
   auto logTruncateKey() -> LogTruncateKeyType;
   struct LogTruncateRow
   {
      BlockNum start;

      static const auto db = psibase::DbId::nativeSubjective;
      auto              key() const -> LogTruncateKeyType;
      PSIO_REFLECT(LogTruncateRow, start)
   };
   using LogTruncateTable = Table<LogTruncateRow, SingletonKey{}>;

   struct LogMessage
   {
      enum class Severity : std::uint32_t
      {
         debug,
         info,
         notice,
         warning,
         error,
         critical,
      };
      std::string                  message;
      Severity                     severity = Severity::info;
      std::optional<AccountNumber> service;
      PSIO_REFLECT(LogMessage, severity, attr(message, utf8), service)
   };

   using SocketKeyType = std::tuple<std::uint16_t, std::uint8_t, std::int32_t>;
   auto socketPrefix() -> KeyPrefixType;
   auto socketKey(std::int32_t fd) -> SocketKeyType;
   struct SocketRow
   {
      // Well-known fds
      static constexpr std::int32_t producer_multicast = 0;
      static constexpr std::int32_t log                = 1;
      static constexpr std::int32_t unreservedStart    = 2;

      std::int32_t fd;
      SocketInfo   info;

      static const auto db = psibase::DbId::nativeSession;
      auto              key() const -> SocketKeyType;
      PSIO_REFLECT(SocketRow, fd, info)
   };
   using SocketTable = Table<SocketRow, &SocketRow::fd>;

   enum class RunMode : std::uint8_t
   {
      // No database access, and only services with isAuthService
      // are allowed.
      verify,
      // Access is equivalent to transactions. Changes to the
      // database are allowed, but will be discarded after
      // the action completes.
      speculative,
      // Read-only access to chain state. Read/write access
      // to chain-independent databases.
      rpc,
      // Read-only access to objective state, Read/write access
      // to subjective state. When running in an async context,
      // changes to chain state will be discarded.
      callback,
      // The mode of a RunRow only, and of no action: the node's own
      // check of all the claims of one pushed transaction, under the
      // budget the transaction states (doc/consensus/claims-build.md,
      // 4.5). The row's action is not run: its rawData is the packed
      // SignedTransaction, and nothing else of it is read. The node
      // asks what it asks of the transaction in a block: every check
      // made before a claim's code runs, then the claims in their
      // order, each run given what the runs before it left of the
      // budget, the first that fails ending the check. The token the
      // continuation is given is the tokens of the claims' runs in
      // the order of the claims, 32 bytes each; no byte where the
      // transaction was refused, and the trace then has the
      // refusal's words.
      verifyTransaction,
   };

   // A RunToken is an opaque value that can be used to
   // prove that a particular execution succeeded. Operations
   // that take tokens may skip execution if a token is provided.
   //
   // A token matches an execution if it was created by an
   // execution with the same action, mode, and context.
   //
   // - If the mode is verify, the context consists of all
   //   the verify services.
   // - If the mode is transaction, the context consists of
   //   all objective chain state.
   // - If the mode is rpc or callback, every execution has
   //   a distinct context.
   //
   // - If the token matches, the implementation MAY skip execution
   // - On an active block producer, if the token does not
   //   match, the implementation MUST NOT skip execution
   // - If the implementation receives a non-matching
   //   token, it SHOULD issue a warning
   // - Services that use tokens MUST ensure that only
   //   matching tokens are passed to native
   // - It is implementation-defined whether tokens can
   //   be transferred between nodes.
   using RunToken = std::vector<char>;

   //struct ContinuationArgs
   //{
   //   std::uint64_t id;
   //   TransactionTrace trace;
   //   std::optional<RunToken> token;
   //   PSIO_REFLECT(ContinuationArgs, id, trace, token)
   //};

   /// Identifies a method on a particular service
   struct ServiceMethod
   {
      AccountNumber service;
      MethodNumber  method;
      // A schema names the type (the custom type "ServiceMethod",
      // presented as {service, method}).
      PSIO_REFLECT(ServiceMethod, schemaId("ServiceMethod"), service, method)
   };

   using RunKeyType = std::tuple<std::uint16_t, std::uint8_t, std::uint64_t>;
   auto runPrefix() -> KeyPrefixType;
   auto runKey(std::uint64_t id) -> RunKeyType;

   // The run table holds actions to be run concurrently.
   // An entry may begin executing whenever it is not
   // currently running. Rows with a lower id are preferred,
   // but the order is not guaranteed. After the action
   // finishes, whether successfully or not, the continuation
   // will be run with the trace.
   //
   // The state used to run the action is the head block state
   // whenever execution begins. The continuation is run with
   // the same state as the action.
   //
   // Execution can be terminated at any time. It is the
   // continuation's resposibility to remove the row. Native
   // code does not remove or modify entries in the table.
   // If the row is still present, it will start execution
   // from the beginning.
   //
   // Note: The server itself may be terminated abruptly
   // and this cannot be prevented. When this happens, it is
   // impossible to resume where we left off. Changes committed
   // by commitSubjective (including PSIBASE_SUBJECTIVE_TX)
   // will persist.
   //
   // To implement async cancellation, replace the
   // action with a no-op and the continuation with a
   // cancel handler. N.B. Do not implement cancellation
   // by deleting the row. Deleting it anywhere except the
   // continuation makes it impossible to re-use the id safely.
   //
   // If the row is deleted (don't) or the continuation is
   // changed after execution starts, it is unspecified which
   // version of the continuation is run.
   struct RunRow
   {
      // queue management
      std::uint64_t id;
      // permitted database access.
      RunMode mode;
      // The initial time limit for the action. If the
      // action has sufficient permissions, it can change
      // the limit using setMaxCpuTime. The limit
      // only applies to the action. The continuation is
      // not limited and therefore should be a system service.
      MicroSeconds maxTime;
      // the action to run
      Action        action;
      ServiceMethod continuation;

      static const auto db = psibase::DbId::nativeSubjective;
      auto              key() const -> RunKeyType;
      PSIO_REFLECT(RunRow, id, mode, maxTime, action, continuation)
   };
   using RunTable = Table<RunRow, &RunRow::id>;

   using EnvKeyType = std::tuple<std::uint16_t, std::uint8_t, std::string>;
   auto envPrefix() -> KeyPrefixType;
   auto envKey(std::string_view) -> EnvKeyType;
   struct EnvRow
   {
      std::string       name;
      std::string       value;
      static const auto db = psibase::DbId::nativeSession;
      auto              key() const -> EnvKeyType;
      PSIO_REFLECT(EnvRow, name, value);
   };
   using EnvTable = Table<EnvRow, &EnvRow::name>;

   using HostConfigKeyType = KeyPrefixType;
   auto hostConfigKey() -> HostConfigKeyType;
   // The host config is a JSON object that represents the command line
   // arguments, config file, etc. The contents are implementation
   // defined. It is implementation defined whether the table is
   // writable. If the host config is written, its persistence is
   // implementation defined.
   struct HostConfigRow
   {
      std::string       hostVersion;
      std::string       config;
      static const auto db = psibase::DbId::nativeSession;
      auto              key() const -> HostConfigKeyType;
      PSIO_REFLECT(HostConfigRow, attr(hostVersion, utf8), attr(config, utf8))
   };
   using HostConfigTable = Table<HostConfigRow, SingletonKey{}>;

   auto pendingShutdownKey() -> KeyPrefixType;
   /// If this row is present, it indicates that the server
   /// should halt. args should be JSON. The interpretation
   /// is implementation defined. The effect of overwriting
   /// or removing an existing row is implementation defined.
   ///
   /// psinode recognizes the following fields:
   /// - restart: array of strings: If this is present the args will
   ///   will passed to a new instance after shutdown.
   /// - soft: bool: Only meaningful with restart. Config files will be
   ///   reloaded and any pending config updates will be applied. A new
   ///   session may be started.
   /// - deadline: number: microsecond steady_clock timepoint after which
   ///   any running tasks will be terminated.
   ///
   struct PendingShutdownRow
   {
      std::string args;

      static const auto db = psibase::DbId::nativeSession;
      auto              key() const -> KeyPrefixType;
      PSIO_REFLECT(PendingShutdownRow, attr(args, utf8));
   };
   using PendingShutdownTable = Table<PendingShutdownRow, SingletonKey{}>;

   auto timerKey() -> KeyPrefixType;
   struct TimerRow
   {
      MonotonicTimePointUSec expiration;
      psibase::AccountNumber service;
      psibase::MethodNumber  method;

      static const auto db = psibase::DbId::nativeSession;
      auto              key() const -> KeyPrefixType;
      PSIO_REFLECT(TimerRow, expiration, service, method)
   };
   using TimerTable = Table<TimerRow, SingletonKey{}>;

   // Usage metering (gofractally/psibase#2270): what each identity used of
   // this node. Node-local, never part of consensus. Native code measures
   // and is the only writer; local services read. See psibase/usage.hpp for
   // the identity model and the counters.
   using UsageKeyType = std::tuple<std::uint16_t, std::uint8_t, std::uint8_t, std::string>;
   auto usagePrefix() -> KeyPrefixType;
   auto usageKindPrefix(UsageKind kind)
       -> std::tuple<std::uint16_t, std::uint8_t, std::uint8_t>;
   auto usageKey(const UsageIdentity& identity) -> UsageKeyType;
   struct UsageRow
   {
      // The identity: static_cast<UsageKind>(kind) and its id.
      std::uint8_t kind = 0;
      std::string  id;
      // Seconds since the Unix epoch (the node's wall clock).
      std::uint64_t firstSeen = 0;
      std::uint64_t lastSeen  = 0;
      // The record is dropped when it has not been seen until this time
      // (lastSeen + UsageRetention::seconds(total)). Zero: never (aggregates).
      std::uint64_t keepUntil = 0;
      // Everything since firstSeen.
      UsageCounters total;
      // Recent use: `current` is what was used in the window numbered
      // `window` (wall clock / UsageConfigRow::windowSeconds), `previous`
      // in the one before it.
      std::uint64_t window = 0;
      UsageCounters current;
      UsageCounters previous;

      UsageIdentity identity() const { return {static_cast<UsageKind>(kind), id}; }

      static const auto db = psibase::DbId::nativeSubjective;
      auto              key() const -> UsageKeyType;
      PSIO_REFLECT(UsageRow,
                   kind,
                   attr(id, utf8),
                   firstSeen,
                   lastSeen,
                   keepUntil,
                   total,
                   window,
                   current,
                   previous)
   };
   using UsageTable = Table<UsageRow, CompositeKey<&UsageRow::kind, &UsageRow::id>{}>;

   // The settings the meter runs with, published by native code when the
   // node starts so that the reporting service resolves identities and
   // computes retention the way native does. Absent: metering is off.
   struct UsageConfigRow
   {
      // usage-max-records: live records per kind.
      std::uint64_t maxRecords = 0;
      // usage-window: seconds per window of UsageRow::current / previous.
      std::uint64_t windowSeconds = 0;
      // usage-flush-interval: rows are at most this many seconds old.
      std::uint64_t flushSeconds = 0;
      // usage-retention-base, usage-retention-per-unit, usage-retention-max
      std::uint64_t retentionBase    = 0;
      std::uint64_t retentionPerUnit = 0;
      std::uint64_t retentionMax     = 0;
      // usage-trusted-proxy: address prefixes in text form ("10.0.0.0/8")
      std::vector<std::string> trustedProxies;

      static const auto db = psibase::DbId::nativeSession;
      auto              key() const -> KeyPrefixType;
      PSIO_REFLECT(UsageConfigRow,
                   maxRecords,
                   windowSeconds,
                   flushSeconds,
                   retentionBase,
                   retentionPerUnit,
                   retentionMax,
                   trustedProxies)
   };
   using UsageConfigTable = Table<UsageConfigRow, SingletonKey{}>;
   auto usageConfigKey() -> KeyPrefixType;

   // A message to native code, not a stored row: writing it tells the meter
   // that the request on socket `fd` is authenticated as `account`, and
   // from then on that request's usage is charged to the account instead of
   // the client's address. Native consumes the write; nothing is stored and
   // nothing can be read back. Only a local service can write it
   // (nativeSession); x-http does, after the login token has been verified.
   using SocketIdentityKeyType = std::tuple<std::uint16_t, std::uint8_t, std::int32_t>;
   auto socketIdentityKey(std::int32_t fd) -> SocketIdentityKeyType;
   struct SocketIdentityRow
   {
      std::int32_t  fd;
      AccountNumber account;
      // For a request with no session (`account` is then null): the account
      // of the app host it was sent to. The request stays counted against
      // the client's address and is counted against this host as well
      // (gofractally/psibase#2328, 4.1).
      AccountNumber host;
      // For a request with no session: the id of the browser it came from,
      // if it carried the node's cookie for a browser that is not signed
      // in, and empty otherwise. The request is counted against this
      // visitor as well.
      std::string visitor;

      static const auto db = psibase::DbId::nativeSession;
      auto              key() const -> SocketIdentityKeyType;
      PSIO_REFLECT(SocketIdentityRow, fd, account, host, attr(visitor, utf8))
   };
   using SocketIdentityTable = Table<SocketIdentityRow, &SocketIdentityRow::fd>;

   // A message to native code, not a stored row: writing it tells the meter
   // that run `run` was posted for `account`, and from then on that run,
   // its continuation and the runs they post are charged to the account
   // instead of whoever was executing when the run's row was written (a
   // timer callback is nobody: the node). Native consumes the write;
   // nothing is stored and nothing can be read back.
   //
   // Native accepts it only
   // - from the code of the local service x-run (whoever else holds a
   //   handle to nativeSession is refused): x-run::postFor writes it and
   //   decides who may ask it to;
   // - for an account (the row cannot name any other kind of identity; an
   //   account that is not a valid name is refused);
   // - while the RunRow of `run` exists as the writer sees it (the same
   //   section that posted it). A run that does not exist is refused, so
   //   nothing waits for a future run with that number.
   using RunOriginKeyType = std::tuple<std::uint16_t, std::uint8_t, std::uint64_t>;
   auto runOriginKey(std::uint64_t run) -> RunOriginKeyType;
   struct RunOriginRow
   {
      std::uint64_t run;
      AccountNumber account;

      static const auto db = psibase::DbId::nativeSession;
      auto              key() const -> RunOriginKeyType;
      PSIO_REFLECT(RunOriginRow, run, account)
   };
   using RunOriginTable = Table<RunOriginRow, &RunOriginRow::run>;

   // A message to native code, not a stored row: writing it says that the
   // request on socket `fd` is an admin's. The node answers a request for
   // one of its own addresses (`/native/...`) only when the request was
   // said to be. Native consumes the write; nothing is stored and nothing
   // can be read back. It is taken only from the code of the local service
   // x-admin, which writes it once its check of the request has passed.
   using AdminSocketKeyType = std::tuple<std::uint16_t, std::uint8_t, std::int32_t>;
   auto adminSocketKey(std::int32_t fd) -> AdminSocketKeyType;
   struct AdminSocketRow
   {
      std::int32_t fd;

      static const auto db = psibase::DbId::nativeSession;
      auto              key() const -> AdminSocketKeyType;
      PSIO_REFLECT(AdminSocketRow, fd)
   };
   using AdminSocketTable = Table<AdminSocketRow, &AdminSocketRow::fd>;

   // Whether the node hands the UI events that carry the notify mark
   // (UiEvent.hpp, eventNotifyBit) to the node-local service x-notify,
   // once their block is irreversible (gofractally/psibase#2856).
   //
   // One writer and one reader. The node takes a put or a removal of the
   // row from the code of the local service x-notify only, whatever else
   // holds a handle to nativeSubjective. The Rust node reads it, at start
   // and when it is written. This node holds a write of the row to the
   // same rule and does nothing with the row: it has no outlet
   // (gofractally/psibase#2857).
   auto markedOutletKey() -> KeyPrefixType;
   struct MarkedOutletRow
   {
      bool on = false;

      static const auto db = psibase::DbId::nativeSubjective;
      auto              key() const -> KeyPrefixType;
      PSIO_REFLECT(MarkedOutletRow, on)
   };
   using MarkedOutletTable = Table<MarkedOutletRow, SingletonKey{}>;

   // A commit a block included (Block::deltaCommits), without its proof:
   // what a reveal is counted against
   // (doc/consensus/delta-set-attestation.md, C3). Written by the node
   // when it applies the block, never by a service (nativeConstrained
   // does not know the table and refuses a write to it); removed by the
   // block that reveals a set at or after `through`. 44 bytes.
   //
   // The key is the table (2 bytes), the index (1 byte), the checkpoint
   // (4 bytes) and the producer (8 bytes), every number big-endian as
   // keys are: 15 bytes. The rows of one checkpoint are together, in the
   // order of the producers' numbers, and the checkpoints are in order.
   using DeltaCommitKeyType = std::tuple<std::uint16_t, std::uint8_t, BlockNum, AccountNumber>;
   auto deltaCommitKey(BlockNum through, AccountNumber producer) -> DeltaCommitKeyType;
   // What every key of a commit begins with (3 bytes)
   auto deltaCommitPrefix() -> KeyPrefixType;
   struct DeltaCommitRow
   {
      AccountNumber producer;
      BlockNum      through = 0;
      Checksum256   commit  = {};

      static constexpr auto db = psibase::DbId::native;
      auto                  key() const -> DeltaCommitKeyType;
      PSIO_REFLECT(DeltaCommitRow, definitionWillNotChange(), producer, through, commit)
      friend bool operator==(const DeltaCommitRow&, const DeltaCommitRow&) = default;
   };

   // Blocks `first` to `last`, each of which left a change of the
   // producers pending (the state after it has consensus.next)
   struct ProducerChangeBlocks
   {
      BlockNum first = 0;
      BlockNum last  = 0;
      PSIO_REFLECT(ProducerChangeBlocks, definitionWillNotChange(), first, last)
      friend bool operator==(const ProducerChangeBlocks&, const ProducerChangeBlocks&) = default;
   };

   // What the chain knows of attested delta sets besides the commits: the
   // set revealed last and the block that revealed it, the set attested
   // last (C8) and the block that revealed that one, and the blocks that
   // are within a change of the producers (C9: no commit for such a block
   // is valid). Written by the node, never by a service. Absent until a
   // block is within a change or reveals a set.
   //
   // `attested` follows `revealed` in the first block whose commitNum, as
   // the node sets it when it starts the block, is at least `revealedAt`:
   // so the state of any block names the newest set that is attested in
   // that block's chain, at most one block late.
   struct DeltaAttestRow
   {
      std::optional<DeltaSetRef> revealed;
      // The block whose header revealed `revealed` (0 with none)
      BlockNum                   revealedAt = 0;
      std::optional<DeltaSetRef> attested;
      // The block whose header revealed `attested` (0 with none)
      BlockNum attestedAt = 0;
      // In order, none touching the next. Those that end at or before a
      // revealed checkpoint are dropped by the block that reveals it.
      std::vector<ProducerChangeBlocks> changes;

      static constexpr auto db = psibase::DbId::native;
      static auto           key() -> KeyPrefixType;
      PSIO_REFLECT(DeltaAttestRow, revealed, revealedAt, attested, attestedAt, changes)
      friend bool operator==(const DeltaAttestRow&, const DeltaAttestRow&) = default;
   };
   auto deltaAttestKey() -> KeyPrefixType;

   // The record of recent blocks (doc/consensus/claims-build.md, 2.2): the
   // id of the block a transaction names with `Tapos::refBlockIndex`, by
   // slot. A block that becomes the head is written to each slot its
   // number writes (psibase/claims.hpp, recentBlockSlots), where the
   // status row is written at the end of the block. Written by the node,
   // never by a service, and never removed.
   using RecentBlockKeyType = std::tuple<std::uint16_t, std::uint8_t, std::uint8_t>;
   auto recentBlockKey(std::uint8_t slot) -> RecentBlockKeyType;
   struct RecentBlockRow
   {
      std::uint8_t slot    = 0;
      Checksum256  blockId = {};

      static constexpr auto db = psibase::DbId::native;
      auto                  key() const -> RecentBlockKeyType;
      // 33 bytes packed
      PSIO_REFLECT(RecentBlockRow, definitionWillNotChange(), slot, blockId)
      friend bool operator==(const RecentBlockRow&, const RecentBlockRow&) = default;
   };
   // (for a service that reads the record: it never writes it)
   using RecentBlockTable = Table<RecentBlockRow, &RecentBlockRow::slot>;

   // The event root (doc/consensus/provable-state.md) of the last block that
   // had merkle events. The node puts it at the end of such a block, so the
   // next block reads it from its start on. If `blockNum` is not the head's,
   // the head had no event and its event root is 20 zero bytes. 24 bytes
   // packed.
   auto eventRootKey() -> KeyPrefixType;
   struct EventRootRow
   {
      BlockNum                     blockNum  = 0;
      std::array<std::uint8_t, 20> eventRoot = {};

      static constexpr auto db = psibase::DbId::native;
      auto                  key() const -> KeyPrefixType;
      PSIO_REFLECT(EventRootRow, definitionWillNotChange(), blockNum, eventRoot)
      friend bool operator==(const EventRootRow&, const EventRootRow&) = default;
   };

   // Both parts of the `merkleRoot` of header `blockNum + 1`, where block
   // `blockNum` had merkle events. The node puts it at the end of block
   // `blockNum + 1`. 44 bytes packed.
   auto provenRootsKey() -> KeyPrefixType;
   struct ProvenRootsRow
   {
      BlockNum                     blockNum  = 0;
      std::array<std::uint8_t, 20> stateRoot = {};
      std::array<std::uint8_t, 20> eventRoot = {};

      static constexpr auto db = psibase::DbId::native;
      auto                  key() const -> KeyPrefixType;
      PSIO_REFLECT(ProvenRootsRow, definitionWillNotChange(), blockNum, stateRoot, eventRoot)
      friend bool operator==(const ProvenRootsRow&, const ProvenRootsRow&) = default;
   };

   // The claim gas record (doc/consensus/claims.md, section 7;
   // claims-build.md, 4.2): the chain's limit for the proofs of one
   // transaction and its charge for making one verify code ready, the pair
   // that was in force before, and the number of the block that changed
   // it (claim_gas::Record). One row of the `native` database, table
   // claimGasTable (32); its key is the table and the index, 3 bytes.
   //
   // THE FORM IS THE RUST LIBRARY'S ROW, read from it member by member:
   // `ClaimGasRow` of rust/psibase/src/native_tables.rs (lines 228 to 238
   // when this was written). limit, setup, previousLimit and
   // previousSetup, 8 bytes each, then changeBlock, 4; least significant
   // byte first; 36 bytes packed, with nothing before the members (the
   // definition will not change). Both rows are held to `table` of
   // doc/consensus/vectors/claim-gas.json, its number, key, default and
   // row: this one by the case "claims: the claim gas row is the bytes
   // the vectors say" (tests/claims_vectors.cpp), that one by
   // `the_claim_gas_row_is_the_bytes_the_vectors_say`.
   //
   // Absent: ClaimGasRow{}, the record of a chain that never set a pair
   // (the default pair as both pairs, never changed). A service with a
   // write handle to `native` writes the row and the Rust node program
   // holds each put to the record's rule. This declaration is for the
   // services, which read the row; the node program written in C++ does
   // not read it yet (doc/consensus/claims-build.md, 4.9).
   struct ClaimGasRow
   {
      // The pair in force
      std::uint64_t limit = claim_gas::defaultLimit;
      std::uint64_t setup = claim_gas::defaultSetup;
      // The pair before it: what a transaction is held to that names a
      // block before `changeBlock`
      std::uint64_t previousLimit = claim_gas::defaultLimit;
      std::uint64_t previousSetup = claim_gas::defaultSetup;
      // The block in which the pair changed; 0 where it never did
      BlockNum changeBlock = 0;

      static constexpr auto db = psibase::DbId::native;
      static auto           key() -> KeyPrefixType
      {
         return std::tuple{claimGasTable, nativeTablePrimaryIndex};
      }

      // The record the row holds
      constexpr claim_gas::Record record() const
      {
         return claim_gas::Record{
             .current     = {.limit = limit, .setup = setup},
             .previous    = {.limit = previousLimit, .setup = previousSetup},
             .changeBlock = changeBlock,
         };
      }

      // 36 bytes packed
      PSIO_REFLECT(ClaimGasRow,
                   definitionWillNotChange(),
                   limit,
                   setup,
                   previousLimit,
                   previousSetup,
                   changeBlock)
      friend bool operator==(const ClaimGasRow&, const ClaimGasRow&) = default;
   };
   using ClaimGasTable = Table<ClaimGasRow, SingletonKey{}>;

   struct Native
   {
      using Tables = ExternTables<void,
                                  StatusTable,
                                  CodeTable,
                                  CodeByHashTable,
                                  void,
                                  WasmConfigTable,
                                  WasmConfigTable,
                                  ConfigTable,
                                  NotifyTable,
                                  BlockDataTable,
                                  ConsensusChangeTable,
                                  SnapshotTable,
                                  ScheduledSnapshotTable,
                                  LogTruncateTable,
                                  SocketTable,
                                  RunTable,
                                  EnvTable,
                                  HostConfigTable,
                                  PendingShutdownTable,
                                  TimerTable,
                                  UsageTable,
                                  UsageConfigTable,
                                  SocketIdentityTable,
                                  RunOriginTable,
                                  // 24, 25 and 26 are the node's own: no
                                  // service opens them here
                                  void,
                                  void,
                                  void,
                                  AdminSocketTable,
                                  // 28 is the node's own
                                  void,
                                  MarkedOutletTable,
                                  // 30 is the node's own; a service
                                  // reads it
                                  RecentBlockTable,
                                  // 31 is the number of no table:
                                  // `void` holds its place
                                  void,
                                  // 32: a service writes it
                                  ClaimGasTable>;
      static Tables tables(KvMode mode = KvMode::readWrite)
      {
         return Tables{proxyKvOpen(DbId::native, {}, mode), mode};
      }
      static Tables tablesDirect(KvMode mode = KvMode::readWrite)
      {
         return Tables{UniqueKvHandle{kvOpen(DbId::native, {}, mode)}, mode};
      }
      static Tables subjective(KvMode mode = KvMode::readWrite)
      {
         return Tables{proxyKvOpen(DbId::nativeSubjective, {}, mode), mode};
      }
      static Tables subjectiveDirect(KvMode mode = KvMode::readWrite)
      {
         return Tables{UniqueKvHandle{kvOpen(DbId::nativeSubjective, {}, mode)}, mode};
      }
      static Tables session(KvMode mode = KvMode::readWrite)
      {
         return Tables{proxyKvOpen(DbId::nativeSession, {}, mode), mode};
      }
      static Tables sessionDirect(KvMode mode = KvMode::readWrite)
      {
         return Tables{UniqueKvHandle{kvOpen(DbId::nativeSession, {}, mode)}, mode};
      }
   };

   /// What the code stored under this hash, type and version states it
   /// inflates to, or nothing where no such code is stored. `native`: the
   /// tables the code's row is in (Native::tables, Native::subjective).
   ///
   /// Only the first bytes of the row are read, not the code: a service
   /// that counts every code of a chain would otherwise hold all of it in
   /// its memory at once. They are the size of the row's fixed part (4
   /// bytes), codeHash (32), vmType, vmVersion and inflatedSize (4), as
   /// `row` of vectors/stored-code.json shows them.
   inline std::optional<std::uint32_t> storedCodeSize(const Native::Tables& native,
                                                      const Checksum256&    codeHash,
                                                      std::uint8_t          vmType,
                                                      std::uint8_t          vmVersion)
   {
      constexpr std::size_t at = 4 + 32 + 1 + 1;
      char                  head[at + sizeof(std::uint32_t)];
      const auto key  = psio::encode(psio::key{}, codeByHashKey(codeHash, vmType, vmVersion));
      const auto size = raw::kvGet(native.handle, key.data(), key.size(), head, sizeof(head), 0);
      if (size < 0)
         return std::nullopt;
      check(static_cast<std::uint64_t>(size) >= sizeof(head), "CodeByHashRow has invalid format");
      std::uint32_t inflatedSize;
      std::memcpy(&inflatedSize, head + at, sizeof(inflatedSize));
      return inflatedSize;
   }

#ifndef __wasm__
   // FOR NATIVE PROGRAMS ONLY (compressCode, psibase/storedCode.hpp).

   /// The row of a module that is compressed here, quickly: for a test's
   /// service or a service of the node's own. (The Rust library's
   /// `CodeByHashRow::of_module`: the same bytes, so the same hash.)
   template <typename Module>
   CodeByHashRow codeRowOfModule(const Module& module, std::uint8_t vmType, std::uint8_t vmVersion)
   {
      auto stated = compressCode(
          {reinterpret_cast<const char*>(std::data(module)), std::size(module)}, true);
      return {.codeHash     = sha256(stated.code.data(), stated.code.size()),
              .vmType       = vmType,
              .vmVersion    = vmVersion,
              .inflatedSize = stated.inflatedSize,
              .code         = {stated.code.begin(), stated.code.end()}};
   }

   /// A service of the first block from its module, compressed here,
   /// quickly. (The Rust library's `GenesisService::of_module`.)
   template <typename Module>
   GenesisService genesisServiceOfModule(AccountNumber service,
                                         std::uint64_t flags,
                                         std::uint8_t  vmVersion,
                                         const Module& module)
   {
      auto stated = compressCode(
          {reinterpret_cast<const char*>(std::data(module)), std::size(module)}, true);
      return {.service      = service,
              .flags        = flags,
              .vmType       = 0,
              .vmVersion    = vmVersion,
              .inflatedSize = stated.inflatedSize,
              .code         = std::move(stated.code)};
   }
#endif

}  // namespace psibase
