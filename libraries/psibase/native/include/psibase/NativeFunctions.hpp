#pragma once

#include <psibase/BucketSet.hpp>
#include <psibase/ExecutionContext.hpp>
#include <psibase/Failure.hpp>
#include <psibase/indexGas.hpp>

#include <psibase/nativeTables.hpp>
#include <span>
#include <string_view>

namespace psibase
{
   struct NativeFunctions
   {
      Database&           database;
      TransactionContext& transactionContext;
      const DbMode&       dbMode;
      CodeRow             code               = {};
      ActionContext*      currentActContext  = nullptr;  // Changes during recursion
      ExecutionContext*   currentExecContext = nullptr;

      std::vector<char> result_value;

      // What the engine that runs the code gives a host function of the
      // instance it was called from. Set by the engine's context.
      //
      // The instance's linear memory as it is now: its size changes when
      // the instance grows it, so it is asked for again after any wasm of
      // the instance has run (psibase_alloc).
      std::span<char> (*callerMemory)(NativeFunctions&) = nullptr;
      // Calls the instance's export psibase_alloc(size) on the stack budget
      // that is set now, and returns what it returned: the instance's word,
      // not checked.
      std::uint32_t (*callerAlloc)(NativeFunctions&, std::uint32_t size) = nullptr;
      // Sets the stack budget of the instance: what a call that re-enters
      // it starts with. (What is left of it is
      // currentExecContext->remainingStack().)
      void (*setRemainingStack)(NativeFunctions&, std::uint32_t bytes) = nullptr;
      // Whether the module exports psibase_alloc
      bool hasAlloc = false;
      // The memory of the running call is a 16-bit one; the span rule
      // reads it. psizam's own engines set it for the length of a host
      // call (host_memory16_scope); the wasmtime context sets it once, when
      // it creates its instance.
      bool psizam_memory16 = false;
      // The instance's psibase_alloc is running for a host call of its own:
      // any host call it makes but abortMessage fails.
      bool inAlloc = false;

      // Takes gas from the running instance, for the host calls of an index
      // service (psibase/indexGas.hpp). False, with nothing left, if less
      // is left than is asked; true, with nothing taken, where no gas is
      // counted (the thread of the services that cannot fail). Set by the
      // engine that counts gas.
      bool (*takeGas)(NativeFunctions&, std::uint64_t gas) = nullptr;
      // THE INSTANCE IS OF THE ENGINES THAT COUNT A CLAIM'S GAS
      // (WasmCache::forClaims): its calls to the node are paid from its
      // gas (doc/consensus/claims-build.md, 4.1, "The node's calls";
      // psibase/claimDraws.hpp). Set by the engine, once, where the
      // context is made.
      bool claimGas = false;
      // The gas the running instance has left, and what it may use from
      // here on: for the call between codes, with which the gas of a
      // counted run goes (4.4, "The order of calls"). Nothing, and nothing
      // set, where no gas is counted. Set by the engine that counts gas.
      std::optional<std::uint64_t> (*gasLeft)(NativeFunctions&) = nullptr;
      void (*setGas)(NativeFunctions&, std::uint64_t gas)       = nullptr;
      // Draws, from the gas of the running instance, the pages its memory
      // grew by since the run last paid for its pages (4.1, "Memory"): at
      // a call to the node by a counted run of verify code, before the
      // call is charged or looked at. A run that cannot pay is over its
      // budget. Set by the engine that counts a claim's gas.
      void (*payGrownAtCall)(NativeFunctions&) = nullptr;
      // Every host function begins here when the instance is making room
      // (inAlloc), the transaction is aborting, the service is an index
      // service or the run is a counted claim's: refused, or paid for.
      void hostEnter(std::string_view name, index_gas::Rule rule);
      // A counted run of verify code pays `gas` from its instance, or is
      // over its budget (failClaimRunOver).
      void claimCharge(std::uint64_t gas);
      // THE BYTES THE NODE COPIES out of or into the caller's memory, in
      // the calls verify code may make: a counted run of verify code pays
      // claim_draws::byteCopied for each and nothing more; any other
      // execution pays as for the bytes of any call (chargeBytes). Taken
      // once the bytes are found inside the memory and before they are
      // copied.
      void chargeCopied(std::uint64_t bytes);
      // An index service enters a host function: refused, or paid for.
      void indexEnter(std::string_view name, index_gas::Rule rule);
      // An index service pays `gas`, or its event is out of gas.
      void chargeGas(std::uint64_t gas);
      // An index service pays for the bytes a call reads or writes; nothing
      // for any other execution.
      void chargeBytes(std::uint64_t bytes);

      // A (pointer, length) pair of the caller's memory that a host function
      // was given as two integers, held to the one rule of every engine: a
      // pair that is not inside the memory fails with "host span is outside
      // linear memory" (Cause::argument); of no bytes nothing is handed
      // over and the pointer may be anything (a 16-bit memory refuses one
      // past its end even then). Every host function takes its pairs in the
      // order of its arguments, after hostEnter and before anything else:
      // the order of the Rust node, which loads them as the arguments of
      // the call.
      std::span<char> bytesAt(std::uint32_t ptr, std::uint32_t len);
      // `size` bytes at a pointer the function was given alone: "host
      // pointer is outside linear memory".
      std::span<char> pointerAt(std::uint32_t ptr, std::uint32_t size);
      // The destination rule (doc/consensus/host-api.md, section 1): the
      // answer `bytes`, of an object `full` bytes long, goes to the caller.
      //
      // destSize > 0: into the caller's destSize bytes at dest, all of
      // which must be the instance's memory; at most that many are written
      // and the rest are left as they were; returns `full`. Otherwise the
      // alloc form: dest must be 0, at most -destSize bytes (no cap for 0)
      // are placed where the instance's psibase_alloc says, called once
      // with the exact count and not at all for none; returns
      // (full << 32) | pointer.
      //
      // Everything the host call reads of the caller's memory has been
      // read, and copied, before this is called: the destination may lie
      // over the arguments, and the export may move the memory.
      std::int64_t deliver(std::span<const char> bytes,
                           std::size_t           full,
                           std::uint32_t         dest,
                           std::int32_t          destSize);

      BucketSet buckets;

      // The host functions, in the forms of doc/consensus/host-api.json. A
      // (pointer, length) pair and a (dest, destSize) pair are integers:
      // the function holds them to the caller's memory itself (bytesAt,
      // deliver).

      // The remainder of the last result that is not a database read's
      std::int64_t getResult(std::uint32_t dest, std::int32_t destSize, std::uint32_t offset);
      void         writeConsole(std::uint32_t str, std::uint32_t len);
      void         abortMessage(std::uint32_t str, std::uint32_t len);
      int32_t      clockTimeGet(std::uint32_t id, std::uint32_t time);
      void         getRandom(std::uint32_t dest, std::uint32_t len);
      void         setMaxCpuTime(std::uint64_t nanoseconds);
      // The size of the callee's return value, or -size - 1 of the bytes of
      // its abort; in the alloc form that number above the pointer.
      std::int64_t call(std::uint64_t sender,
                        std::uint64_t service,
                        std::uint64_t method,
                        std::uint32_t args,
                        std::uint32_t argsLen,
                        std::uint64_t flags,
                        std::uint32_t dest,
                        std::int32_t  destSize);
      void         setRetval(std::uint32_t data, std::uint32_t len);
      uint32_t     kvOpen(std::uint32_t db,
                          std::uint32_t prefix,
                          std::uint32_t prefixLen,
                          std::uint32_t mode);
      uint32_t     kvOpenAt(std::uint32_t handle,
                            std::uint32_t prefix,
                            std::uint32_t prefixLen,
                            std::uint32_t mode);
      void         kvClose(std::uint32_t handle);
      void         exportHandles(std::uint32_t data, std::uint32_t len);
      std::int64_t importHandles(std::uint32_t dest, std::int32_t destSize);
      // flags 0: put; 1: only if no row is there; 2: only if one is.
      // Returns the size of the row that was there, -1 for none, -2 where
      // the service may not know (a database it does not read).
      std::int64_t kvPut(std::uint32_t handle,
                         std::uint32_t key,
                         std::uint32_t keyLen,
                         std::uint32_t value,
                         std::uint32_t valueLen,
                         std::uint32_t flags);
      void         kvRemove(std::uint32_t handle, std::uint32_t key, std::uint32_t keyLen);
      // (more << 32) | rows removed
      std::int64_t kvRemoveRange(std::uint32_t handle,
                                 std::uint32_t lower,
                                 std::uint32_t lowerLen,
                                 std::uint32_t upper,
                                 std::uint32_t upperLen,
                                 std::uint32_t flags,
                                 std::uint32_t maxRows);
      // The size of the value, by the destination rule; -1 for no row
      std::int64_t kvGet(std::uint32_t handle,
                         std::uint32_t key,
                         std::uint32_t keyLen,
                         std::uint32_t dest,
                         std::int32_t  destSize,
                         std::uint32_t offset);
      // One packed ScanResult, by the destination rule
      std::int64_t kvScan(std::uint32_t handle,
                          std::uint32_t lower,
                          std::uint32_t lowerLen,
                          std::uint32_t upper,
                          std::uint32_t upperLen,
                          std::uint32_t flags,
                          std::uint32_t dest,
                          std::int32_t  destSize,
                          std::uint32_t maxRows,
                          std::uint32_t maxValue);
      std::int64_t kvGetStorageUsage(std::uint32_t dest, std::int32_t destSize);
      // What kvGetStorageUsage answers, for a caller that is not a service (the tester)
      std::vector<char> storageUsage();

      void checkoutSubjective();
      bool commitSubjective();
      void abortSubjective();

      int32_t socketOpen(std::uint32_t args, std::uint32_t len);
      int32_t socketSend(int32_t fd, std::uint32_t msg, std::uint32_t len, std::uint32_t flags);
      int32_t socketSetFlags(int32_t fd, std::uint32_t mask, std::uint32_t value);

      // UI events (gofractally/psibase#2311)
      void    emitEvent(std::uint32_t kind, std::uint32_t event, std::uint32_t len);
      int32_t socketSubscribe(int32_t fd, std::uint32_t subscription, std::uint32_t len);
      // The history indexer (gofractally/psibase#2311): a node-local
      // service registers the region of its memory that the chain thread
      // writes a block's history events into, and waits for them.
      // eventsWait returns how far the region is the block's, or
      // 0xffffffff (the block is over), 0xfffffffe (it was dropped),
      // 0xfffffffd (the contents moved to the front: read from 0 again).
      uint32_t eventsRegion(std::uint32_t region, std::uint32_t len);
      uint32_t eventsWait(std::uint32_t region, std::uint32_t len, std::uint32_t consumed);

      // The node's vault (doc/consensus/host-api.md, section 17): a
      // node-local service hands the node a packed vault request
      // (psibase/vault.hpp); the packed reply is the call's result
      // (getResult) and its size is returned. It fails only for a caller
      // that may not ask at all. This node has no vault yet, and every
      // reply says so.
      uint32_t vault(std::uint32_t request, std::uint32_t len);

      // The file's bytes, by the destination rule; -1 if it cannot be read
      std::int64_t readFile(std::uint32_t path,
                            std::uint32_t pathLen,
                            std::uint32_t dest,
                            std::int32_t  destSize);

      // SHA-256 of `data`, written to the 32 bytes at `out`. For every
      // service in every kind of run: it reads the caller's memory and
      // nothing else. Both ranges are checked against the caller's memory
      // before anything runs; they may overlap, since the digest is complete
      // before it is written. The current result is not touched.
      // The Rust node's twin is `sha256` in psinode-native's
      // native_functions.rs (INDEX-THREADS.md, "The sha256 host call").
      void sha256(std::uint32_t data, std::uint32_t len, std::uint32_t out);

      // Index requests (psibase/indexRequests.hpp; the Rust node's
      // INDEX-THREADS.md, "Index requests"). A transaction asks for `key`
      // and `value` (with bit 0 of `flags`: a tombstone for `key`) to be
      // given to the index service `service` on index thread `thread`,
      // with `gas` for the work. Returns the request's number among the
      // block's index requests. Both pairs are held to the caller's
      // memory, the value's too when it is not read.
      std::uint32_t indexEvent(std::uint64_t gas,
                               std::uint32_t thread,
                               std::uint64_t service,
                               std::uint32_t keyPtr,
                               std::uint32_t keyLen,
                               std::uint32_t valuePtr,
                               std::uint32_t valueLen,
                               std::uint32_t flags);
      // An index service that cannot fail reports the root of what it
      // keeps (32 bytes). The root the chain's root service reports is the
      // block's; what another service reports is not kept.
      void indexSetRoot(std::uint32_t rootPtr, std::uint32_t rootLen);
      // The sum of the gas stated in the index requests of the transaction
      // so far. For a privileged service, in a transaction.
      std::uint64_t indexGasStated();
      // A number no other call returns in the life of the chain
      // (gofractally/psibase#2580): the block the run belongs to in the
      // high half, then a byte for the database root the caller writes (0:
      // the main state), then how many calls the block has answered before
      // this one. For a transaction; any service. One execution is answered
      // sequenceShare times and no more.
      std::uint64_t getSequence();
      // The accounts this execution has called so far in its own run mode
      // (doc/consensus/service-count.md, "What a privileged service is
      // told"; doc/consensus/host-api.md, section 10): 8 bytes each, the
      // low byte first, the lowest number first, by the destination rule.
      // For a privileged service: code named by its hash has no flag and
      // is refused in the same words. An index service is refused before
      // this (index_gas::rules). The twin of the Rust node's
      // get_called_services.
      std::int64_t getCalledServices(std::uint32_t dest, std::int32_t destSize);

      // Plain files of the calling node-local service (FileStore.hpp)
      std::int32_t fileAppend(std::uint32_t name,
                              std::uint32_t nameLen,
                              std::uint32_t data,
                              std::uint32_t dataLen);
      std::int32_t fileCommit(std::uint32_t pending,
                              std::uint32_t pendingLen,
                              std::uint32_t name,
                              std::uint32_t nameLen);
      std::int32_t fileRemove(std::uint32_t name, std::uint32_t nameLen, std::uint32_t pending);
      // The size itself; -1 for no file
      std::int64_t fileSize(std::uint32_t name, std::uint32_t nameLen, std::uint32_t pending);
      // The length asked for is the destination's size, at most
      // maxFileRead a call; -1 for no file
      std::int64_t fileRead(std::uint32_t name,
                            std::uint32_t nameLen,
                            std::uint64_t offset,
                            std::uint32_t dest,
                            std::int32_t  destSize);
   };  // NativeFunctions

   // A row of `native` that reaches the store without a block that writes
   // it: a record of a delta or of a set that a joining node applies
   // (state_delta::apply; doc/consensus/state-deltas.md, section 12). The
   // bytes are a peer's, and the node reads these rows afterwards as rows
   // it wrote. So the row is held to what a put by a service is held to
   // in a block, by the table in its key, without the parts that need the
   // block (the row before, the transaction):
   //
   //   1 status              the form (exactly a packing), the key
   //   2 code                the form, the key of its codeNum
   //   3 codeByHash          the form, codeHash is the hash of the code,
   //                         the key
   //   5, 6 wasm config      the form, the key, the limits
   //   7 config              the form, the key, the limits
   //   8 notify              nothing (a put in a block gets no check)
   //   12 scheduledSnapshot  the form, the key
   //   25 deltaCommit        the form, the key (the node alone writes
   //   26 deltaAttest        these; they are state as the others are)
   //   32 claim gas          the form, the key (never removed)
   //   34 code entries       the canonical form (codeEntriesRowRefusal):
   //                         the form, the key, the account, the entries
   //   any other             refused
   //
   // Code is not admitted or compiled: a node that joined admits a
   // service's code when it first runs it.
   //
   // Throws std::runtime_error with the write check's own text. The
   // caller says which table (state_delta::apply: "state delta: native
   // table N: " before it).
   void verifyNativeRowOfDelta(std::span<const char> key, std::span<const char> value);
   // The removal of a row of `native` likewise: the key is of one of the
   // tables above.
   void verifyNativeRemovalOfDelta(std::span<const char> key);

   // THE CLAIM GAS RECORD'S ROW (native table 32,
   // doc/consensus/claims-build.md, 4.2). The texts of a put for the
   // row's form and its key, and of its removal; the texts of the
   // record's own rule are the library's (claim_gas::NotWritten). The
   // Rust node's CLAIM_GAS_ROW_FORMAT, CLAIM_GAS_ROW_KEY and
   // CLAIM_GAS_ROW_REMOVED; `table.removed` of
   // doc/consensus/vectors/claim-gas.json.
   inline constexpr std::string_view claimGasRowFormat  = "ClaimGasRow has invalid format";
   inline constexpr std::string_view claimGasRowKey     = "ClaimGasRow has incorrect key";
   inline constexpr std::string_view claimGasRowRemoved = "the claim gas record is not removed";

   // A service's put of the row of the claim gas record, in the block
   // with the number `block`, where `existing` is the row under `key`
   // before the put. In this order: the row's form (G1) and its key (G2);
   // then the record's own rule, which is the library's
   // (claim_gas::written, G3 to G5): a put that keeps the pair in force
   // keeps the whole record, and one that changes the pair is made no
   // sooner than 1,048,576 blocks after the last change and is the record
   // changed in this block. No value of the limit or the setup is
   // refused. Throws with the text of the first that fails; a refusal
   // fails the put and its transaction. What a put that CHANGES the pair
   // is held to besides (G6: the proofs of the transaction that makes it)
   // is asked where the put is made, of the context that makes it. The
   // twin is native_functions::verify_claim_gas_put, held to the same
   // cases (`table.puts` of doc/consensus/vectors/claim-gas.json).
   void verifyClaimGasPut(std::span<const char>                key,
                          std::span<const char>                value,
                          std::optional<std::span<const char>> existing,
                          BlockNum                             block);

   // The claim gas record of the state `database` reads: the row of
   // native table 32, or the default record where the chain never wrote
   // one. A row that is not a row of the table is an error: no put and no
   // delta leaves one. The twin is native_functions::claim_gas_record.
   claim_gas::Record claimGasRecord(Database& database);

   // WHAT A ROW COSTS in the count of storage
   // (doc/consensus/storage-billing.md): storageCost of its key and its
   // value, but a row of stored code (table 3 of `native`) counts as the
   // larger of its value and 4 times the size it states
   // (doc/consensus/claims.md, section 5).
   std::uint64_t storedRowCost(DbId db, std::span<const char> fullKey, std::span<const char> value);

   // WHAT ONE WRITE ADDS TO THE TWO COUNTERS of the objective databases,
   // for the row under `fullKey` that was `before` and is `after` (none:
   // no row): the difference of what the two cost, to one counter or the
   // other.
   //
   // A ROW OF STORED CODE IS NEVER COUNTED AS REMOVED, whether it is
   // removed or written over by a row that counts less. Code is shared:
   // an account that sets code another uploaded writes no code row and is
   // counted nothing, so whoever let go of it last would be counted the
   // removal of what another's transaction was counted for, or of what
   // nobody was (the rows the first block writes). Code is counted once,
   // when its row is written. (The Rust node's twin is `counted_change`.)
   struct CountedChange
   {
      std::uint64_t added   = 0;
      std::uint64_t removed = 0;
   };
   CountedChange countedChange(DbId                                        db,
                               std::span<const char>                       fullKey,
                               const std::optional<std::span<const char>>& before,
                               const std::optional<std::span<const char>>& after);
}  // namespace psibase
