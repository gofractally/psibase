#include <psibase/FileStore.hpp>
#include <psibase/NativeFunctions.hpp>
#include <psibase/TestVault.hpp>

#include <psibase/EventIndexer.hpp>

#include <psibase/ActionContext.hpp>
#include <psibase/Mount.hpp>
#include <psibase/PsizamPolicy.hpp>
#include <psibase/Rpc.hpp>
#include <psibase/Socket.hpp>
#include <psibase/UiEvent.hpp>
#include <psibase/UiEvents.hpp>
#include <psibase/UsageMeter.hpp>
#include <psibase/WebSocket.hpp>
#include <psibase/chainLimits.hpp>
#include <psibase/claimDraws.hpp>
#include <psibase/claims.hpp>
#include <psibase/deploymentTree.hpp>
#include <psibase/finally.hpp>
#include <psibase/headerValidation.hpp>
#include <psibase/indexRequests.hpp>
#include <psibase/saturating.hpp>
#include <psibase/serviceEntry.hpp>
#include <psibase/vault.hpp>
#include <psio/to_hex.hpp>

#include <sys/stat.h>
#include <unistd.h>
#include <algorithm>
#include <limits>
#include <random>

namespace psibase
{
   namespace
   {
      // checkDbAccess (declared in ExecutionContext.hpp; the comment is
      // where it is used) as an answer: why the access is refused, or null.
      const char* dbAccessRefusal(const DbMode& dbMode, DbId db, bool isRead, bool isWrite)
      {
         // An index request reads and writes the events database of its own
         // thread and nothing else of the chain's (one writer a database).
         if (dbMode.indexThread)
         {
            if (!(*dbMode.indexThread != 0 &&
                  eventsThread(db) == std::uint32_t{*dbMode.indexThread}))
               return "an index service reads and writes the events database of its own thread "
                      "only";
            return nullptr;
         }
         switch (db)
         {
            // The events databases of index threads 1 and up: consensus state
            // that only its index thread writes. Everything else reads one as
            // the block before left it, in any mode but a proof's.
            case DbId::events1:
            case DbId::events2:
            case DbId::events3:
               if (!(dbMode.isSubjective || dbMode.isSync))
                  return "database access disabled during proof verification";
               if (isWrite)
                  return "an events database is written by its index thread only";
               break;
            // Objective databases
            case DbId::native:
            case DbId::service:
               if (!(dbMode.isSubjective || dbMode.isSync))
                  return "database access disabled during proof verification";
               if (isWrite && dbMode.isSubjective)
                  return "database cannot be written in subjective context";
               if (isWrite && !dbMode.isSync)
                  return "database cannot be written in async context";
               break;
            // Subjective databases that follow forks
            case DbId::blockLog:
            case DbId::writeOnly:
               if (isRead && !dbMode.isSubjective)
                  return "subjective databases cannot be read in a deterministic context";
               if (isWrite && !dbMode.isSync)
                  return "database cannot be written in async context";
               break;
            // Chain independent databases
            case DbId::nativeSubjective:
            case DbId::nativeSession:
            case DbId::subjective:
            case DbId::session:
            case DbId::temporary:
               if (!dbMode.isSubjective)
                  return "subjective databases cannot be accessed in a deterministic context";
               break;
            // What the node alone writes: the block signatures and the
            // node's records. Read where the block log is read, outside
            // blocks; never written by a service.
            case DbId::blockProof:
            case DbId::blockConfirm:
            case DbId::producerChange:
            case DbId::firstBlock:
            case DbId::deltaReveal:
               if (isWrite)
                  return "database is written by the node only";
               if (isRead && !dbMode.isSubjective)
                  return "service may not read this db, or must use another intrinsic";
               break;
            default:
               return "service may not read this db, or must use another intrinsic";
         }
         return nullptr;
      }
   }  // namespace

   // (who calls, in which run mode, which database: Cause::refused)
   void checkDbAccess(const DbMode& dbMode, DbId db, bool isRead, bool isWrite)
   {
      if (const char* refusal = dbAccessRefusal(dbMode, db, isRead, isWrite))
         fail(Cause::refused, refusal);
   }

   WasmConfigRow wasmConfigOf(Database& db, NativeTableNum table)
   {
      if (auto row = db.kvGet<WasmConfigRow>(WasmConfigRow::db, WasmConfigRow::key(table)))
         return std::move(*row);
      return WasmConfigRow::defaultFor(table);
   }

   std::optional<std::string> limitsRefusal(NativeTableNum table, const WasmConfigRow& row)
   {
      // How many services an execution other than a transaction may
      // call, and calls in another run mode inside a transaction: at
      // least one, and no more than every node can give memory to
      // (WasmConfigRow::executionMemorySlots), whoever writes the row.
      if (auto error = row.executionMemoriesError())
         return std::string(error);
      // No member above the lowest absolute limit of any supported
      // engine (vmOptionCeilings): above it, nodes on different engines
      // would not accept the same code.
      if (auto words = vmOptionCeilingsRefusal(row.vmOptions))
         return words;
      // The limits for proofs have a ceiling of their own for the pages,
      // asked after the ceilings every table has.
      if (table == proofWasmConfigTable && row.vmOptions.max_pages > proofPagesCeiling)
         return "wasm configuration for proofs: max_pages is " +
                std::to_string(row.vmOptions.max_pages) + ", above its ceiling of " +
                std::to_string(proofPagesCeiling);
      // And one for the elements of a table, asked after that of the
      // pages: what a claim's run is granted of them is paid by no count.
      if (table == proofWasmConfigTable &&
          row.vmOptions.max_table_elements > proofTableElementsCeiling)
         return "wasm configuration for proofs: max_table_elements is " +
                std::to_string(row.vmOptions.max_table_elements) + ", above its ceiling of " +
                std::to_string(proofTableElementsCeiling);
      // The floor of the stack: what an entry of a run under this table
      // costs at the least. Under limits with less no such run is
      // entered, whatever the code is: no claim is accepted under such
      // limits for proofs, and under such limits for services no
      // transaction runs, not the one that would mend them
      // (doc/consensus/claims-build.md, 4.3, B2d).
      if (auto words = stackFloorRefusal(
              row.vmOptions, table == proofWasmConfigTable ? proofStackFloor : serviceStackFloor))
         return words;
      // What the constructor of NativeVMOptions refuses
      if (auto words = nativePolicyRefusal(row.vmOptions))
         return std::string(*words);
      return std::nullopt;
   }

   std::optional<std::string> wasmConfigRowRefusal(NativeTableNum        table,
                                                   std::span<const char> key,
                                                   std::span<const char> value)
   {
      if (!psio::validate_strict<WasmConfigRow>(psio::pssz{}, value).ok())
         return std::string("WasmConfigRow has invalid format");
      auto row         = psio::from_pssz<WasmConfigRow>(psio::trusted{value});
      auto expectedKey = psio::to_key(WasmConfigRow::key(table));
      if (key.size() != expectedKey.size() ||
          std::memcmp(key.data(), expectedKey.data(), key.size()) != 0)
         return std::string("WasmConfigRow has incorrect key");
      return limitsRefusal(table, row);
   }

   std::optional<std::string> announcedLimitsRefusal(const BlockHeaderWasmConfig& held,
                                                     const BlockHeaderWasmConfig& announced)
   {
      if (held == announced)
         return std::nullopt;
      return limitsRefusal(proofWasmConfigTable,
                           WasmConfigRow{.numExecutionMemories = announced.numExecutionMemories,
                                         .vmOptions            = announced.vmOptions});
   }

   void checkOwnStateLimits(const BlockHeaderWasmConfig& wasmConfig)
   {
      if (auto words = announcedLimitsRefusal(BlockHeaderWasmConfig{}, wasmConfig))
         throw StoreFailure(std::string(stateLimitsNoBlockWrote) + *words);
   }

   void verifyStateLimits(Database& database)
   {
      for (auto table : {transactionWasmConfigTable, proofWasmConfigTable})
      {
         const auto key = psio::to_key(WasmConfigRow::key(table));
         if (auto value = database.kvGetRaw(DbId::native, key))
            if (auto words = wasmConfigRowRefusal(table, key, *value))
               throw std::runtime_error(std::string(snapshotLimitsNoBlockWrote) + *words);
      }
      // The status row is a peer's bytes, and is read as such
      const auto row = database.kvGetRaw(StatusRow::db, psio::to_key(statusKey()));
      if (!row)
         return;
      if (!psio::validate_pssz<StatusRow>(*row).ok())
         throw std::runtime_error("The status row of the snapshot is not a status row");
      const auto status = psio::from_pssz<StatusRow>(psio::trusted{*row});
      const auto ask    = [](const Consensus& announced)
      {
         if (auto words = announcedLimitsRefusal(BlockHeaderWasmConfig{}, announced.wasmConfig))
            throw std::runtime_error(std::string(snapshotLimitsNoBlockWrote) + *words);
      };
      ask(status.consensus.current);
      if (status.consensus.next)
         ask(status.consensus.next->consensus);
   }

   namespace
   {
      // The table a native key is of: its first bytes, most significant
      // first, whatever the byte order of the host. (Copying them into an
      // integer and reversing it is the same only on a little-endian host.)
      // The key is at least that long.
      NativeTableNum nativeTableOf(std::span<const char> key)
      {
         NativeTableNum table = 0;
         for (std::size_t i = 0; i < sizeof(table); ++i)
            table = static_cast<NativeTableNum>((table << 8) | static_cast<unsigned char>(key[i]));
         return table;
      }

      inline constexpr uint16_t wasi_errno_inval = 28;
      inline constexpr uint16_t wasi_errno_nosys = 52;
      inline constexpr uint16_t wasi_errno_badf   = 8;
      inline constexpr uint16_t wasi_errno_notsup = 58;

      template <typename F>
      auto timeDb(NativeFunctions& self, F f)
      {
         auto start  = std::chrono::steady_clock::now();
         auto result = f();
         self.currentActContext->transactionContext.databaseTime +=
             std::chrono::steady_clock::now() - start;
         return result;
      }

      template <typename F>
      void timeDbVoid(NativeFunctions& self, F f)
      {
         auto start = std::chrono::steady_clock::now();
         f();
         self.currentActContext->transactionContext.databaseTime +=
             std::chrono::steady_clock::now() - start;
      }

      bool isSubjectiveContext(NativeFunctions& self)
      {
         return self.dbMode.isSubjective;
      }

      // What the run mode lets the running code do with a database: the
      // one rule, applied when a handle is opened (kvOpen) and again each
      // time a row is read or written through a handle (checkHandleUse).
      //
      // It is applied at use because a handle outlives the call that opened
      // it: the instance a service runs in for calls in another run mode is
      // the same for both of those modes, so a handle opened for writing in
      // callback mode, where writeOnly may be written, was still there in
      // subjective (rpc) mode in the same transaction, where it may not
      // (gofractally/psibase#2416). The mode is looked at as it is now, so
      // a handle is good again whenever the mode permits what is asked of
      // it. Nothing is read and nothing is locked: the mode and the
      // handle's database are at hand.
      //
      // The stronger form, in which a context that cannot write is given a
      // read-only session before it starts, so that there is nothing for a
      // kept handle to write to, comes with the storage rework.
      using psibase::checkDbAccess;

      // A read or a write through an open handle
      // (gofractally/psibase#2416, see checkDbAccess).
      inline void checkHandleRead(const NativeFunctions& self, const Bucket& bucket)
      {
         checkDbAccess(self.dbMode, bucket.db, true, false);
      }
      inline void checkHandleWrite(const NativeFunctions& self, const Bucket& bucket)
      {
         checkDbAccess(self.dbMode, bucket.db, false, true);
      }

      // Whether `key` is a key of the table of failed events of an events
      // database (psibase/indexRequests.hpp). The write-only database is
      // one of them: it is the events database of index thread 0, the
      // history index, which takes no index request and so has no row of
      // the table. (The Rust node: DbId::events_thread, which answers 0
      // for it.)
      bool inFailedEventsTable(DbId db, std::span<const char> key)
      {
         if (db != DbId::writeOnly && !eventsThread(db))
            return false;
         auto table = psio::to_key(failedIndexEventPrefix());
         return key.size() >= table.size() && !std::memcmp(key.data(), table.data(), table.size());
      }

      // The table of failed events of an events database is the node's: it
      // says what the block's record says, whatever a service would have it
      // say.
      void checkNotFailedEventsTable(DbId db, std::span<const char> key)
      {
         check(!inFailedEventsTable(db, key),
               Cause::argument, "the table of failed events is written by the node only");
      }

      // Whether a row is one of the table of failed events that is erased
      // for the block this read is made in: more than
      // failedIndexEventLifetime after its own block. No read returns it,
      // whether or not this node still stores it, so every node reads the
      // same.
      bool erasedFailedEvent(const NativeFunctions& self,
                             DbId                   db,
                             std::span<const char>  key,
                             std::span<const char>  value)
      {
         if (!inFailedEventsTable(db, key))
            return false;
         FailedIndexEventRow row;
         try
         {
            row = psio::from_pssz<FailedIndexEventRow>(value);
         }
         catch (...)
         {
            return false;
         }
         return row.isErased(self.transactionContext.blockContext.current.header.time);
      }

      // kvGreaterEqual, past the erased rows of the table of failed events
      std::optional<Database::KVResult> greaterEqualNotErased(NativeFunctions&      self,
                                                              DbId                  db,
                                                              std::span<const char> key,
                                                              std::size_t           matchSize)
      {
         auto result = self.database.kvGreaterEqualRaw(db, key, matchSize);
         while (result && erasedFailedEvent(self, db, result->key, result->value))
         {
            // The next key after it
            std::vector<char> next(result->key.begin(), result->key.end());
            next.push_back(0);
            result = self.database.kvGreaterEqualRaw(db, next, matchSize);
         }
         return result;
      }

      // A row found from above (kvLessThan, kvMax). The table is in the
      // order of its blocks, so with an erased row every row of the table
      // below it is erased: what is found is the last row below the table.
      std::optional<Database::KVResult> belowErased(NativeFunctions&                  self,
                                                    DbId                              db,
                                                    std::optional<Database::KVResult> result,
                                                    std::size_t                       matchSize)
      {
         if (!result || !erasedFailedEvent(self, db, result->key, result->value))
            return result;
         auto table = psio::to_key(failedIndexEventPrefix());
         // What was asked for is within the table
         if (matchSize > table.size())
            return std::nullopt;
         return self.database.kvLessThanRaw(db, table, matchSize);
      }

      // The bytes of a row a range call found, as an index service pays
      // for them: the key as the service is given it, and the value.
      std::uint64_t rowBytes(const std::optional<Database::KVResult>& row)
      {
         return row ? row->key.size() + row->value.size() : 0;
      }

      bool keyHasServicePrefix(DbId db)
      {
         return db == DbId::service || db == DbId::writeOnly || db == DbId::subjective ||
                db == DbId::session || db == DbId::temporary;
      }

      struct Writable
      {
         bool chargeable;
         bool refundable;
      };

      Writable getDbWrite(NativeFunctions& self, DbId db, std::span<const char> key)
      {
         if (db == DbId::subjective || db == DbId::session || db == DbId::temporary ||
             db == DbId::nativeSubjective || db == DbId::nativeSession)
         {
            return {false, false};
         }

         if (db == DbId::writeOnly)
         {
            return {!isSubjectiveContext(self), false};
         }

         if (db == DbId::service || db == DbId::native)
         {
            return {true, true};
         }
         // Written on an index thread only (checkDbAccess). Not billed:
         // the bill for index work is not built.
         if (eventsThread(db))
            return {false, false};
         if (db == DbId::blockProof || isNodeRecord(db))
            fail(Cause::refused, "database is written by the node only");
         fail(Cause::refused, "service may not write this db (" +
                                  std::to_string(static_cast<std::uint32_t>(db)) +
                                  "), or must use another intrinsic");
      }

      void verifyStatusRow(std::span<const char>                key,
                           std::span<const char>                value,
                           std::optional<std::span<const char>> oldValue)
      {
         check(psio::validate_strict<StatusRow>(psio::pssz{}, value).ok(),
               Cause::argument, "StatusRow has invalid format");
         // TODO: Verify that only nextConsensus has changed
         auto expectedKey = psio::to_key(statusKey());
         check(key.size() == expectedKey.size() &&
                   !std::memcmp(key.data(), expectedKey.data(), key.size()),
               Cause::argument, "StatusRow has incorrect key");
      }

      // THE CODE UNDER A PRODUCER'S CLAIM IS HELD (doc/consensus/
      // claims-build.md, 5.2): every hash that a claim of `consensus` names
      // is held by an entry of that record's own list. An entry holds a
      // hash where it has that hash; the code row of the entry's account,
      // as `db` has it now, carries the flag isVerify, that hash and vmType
      // 0; and a row of stored code of that hash is there (H.3). Which
      // claims a record has is the library's to say
      // (consensusChange::claimedCode).
      //
      // The node asks it of each record of the status row after a write
      // that can make it false, and of the record a service writes: a
      // write that leaves it false is refused. The Rust node's
      // `claims_are_held` (rust/node/psinode-native/src/header_validation.rs).
      bool claimsAreHeld(Database& db, const Consensus& consensus)
      {
         for (const auto& hash : consensusChange::claimedCode(consensus))
         {
            bool held = false;
            for (const auto& entry : consensus.services)
            {
               if (entry.vmType != 0 || entry.codeHash != hash)
                  continue;
               auto row = db.kvGet<CodeRow>(CodeRow::db, codeKey(entry.codeNum));
               if (row && (row->flags & CodeRow::isVerify) && row->codeHash == hash &&
                   row->vmType == 0)
               {
                  held = true;
                  break;
               }
            }
            if (!held || !codeOfHash(db, hash))
               return false;
         }
         return true;
      }

      // A service writes the status row: what it may ask of the consensus
      // (doc/consensus/header-v2.md, L5). A change it asks for is one of the
      // producers: the verify services are the node's to announce, from the
      // state. Its claims name code that the consensus lists and the state
      // still holds under an entry of the list. In a block that announces the verify
      // services, no change of the producers is asked for. While a change
      // is pending nothing is asked (L6): the pending consensus stays as it
      // is until it is the current one. The genesis block sets both.
      void verifyStatusChange(TransactionContext&                  ctx,
                              std::span<const char>                value,
                              std::optional<std::span<const char>> oldValue)
      {
         using namespace consensusChange;
         auto& bc = ctx.blockContext;
         if (bc.isGenesisBlock)
            return;
         auto                     status = psio::from_pssz<StatusRow>(psio::trusted{value});
         std::optional<StatusRow> old;
         if (oldValue && psio::validate_strict<StatusRow>(psio::pssz{}, *oldValue).ok())
            old = psio::from_pssz<StatusRow>(psio::trusted{*oldValue});
         // The chain's debug status is the genesis record's for good
         check(!old || old->isDebug() == status.isDebug(),
               Cause::argument, "the chain's debug status does not change");
         // What is in office (the producers, the verify services, the
         // limits for proofs that the signatures of blocks are checked
         // under) is the node's to write, where a change ends. A service
         // asks for a change, and what it asks is held there: a put whose
         // consensus in office is not the row's as it was is refused,
         // whatever it has as the change (doc/consensus/claims-build.md,
         // 4.3, "Where limits are held").
         check(!old || old->consensus.current == status.consensus.current, Cause::argument,
               currentNotWritten);
         const PendingConsensus* oldNext =
             old && old->consensus.next ? &*old->consensus.next : nullptr;
         const PendingConsensus* next = status.consensus.next ? &*status.consensus.next : nullptr;
         if ((!oldNext && !next) || (oldNext && next && oldNext->blockNum == next->blockNum &&
                                     oldNext->consensus == next->consensus))
            return;
         // (One asked for in this block is not announced yet: it may be
         // asked for again, or not at all.)
         check(!(oldNext && oldNext->blockNum != status.current.blockNum), Cause::argument, changePending);
         if (!next)
            return;
         const auto& current = status.consensus.current;
         check(!servicesDiffer(current, next->consensus), Cause::argument, changesBoth);
         check(!(bc.servicesChangeDue && producersDiffer(current, next->consensus)), Cause::argument, changesBoth);
         // The claims rule, of the record that is written: every claim
         // names code of the record's own list. And the rule of 5.2 of
         // doc/consensus/claims-build.md: each such hash is held by an
         // entry of that list, as the state's rows are now (an entry whose
         // account lost its flag earlier in this block holds nothing).
         checkClaims(next->consensus);
         check(claimsAreHeld(bc.db, next->consensus), Cause::argument, claimWithoutService);
      }

      // THE CODE UNDER A PRODUCER'S CLAIM STAYS (doc/consensus/
      // claims-build.md, 5.2; header-v2.md, L5, read by hash). ONE RULE,
      // STATED BY ITS RESULT: after every write a service makes, every hash
      // that a claim names, of the record in office and of the pending one
      // where a change is pending, is held by an entry of that record's own
      // list (claimsAreHeld). A write that leaves it false is refused.
      //
      // It is asked AFTER the row is written or removed, of the state as
      // the write leaves it: the put of a code row (its flag taken off, its
      // code replaced, its vmType changed), the removal of one, and the put
      // or the removal of a row of stored code. No list of the ways a write
      // can break the sentence is kept: whatever was done to a row of the
      // two tables, the sentence is asked. What is refused here fails the
      // transaction, whose writes are undone with it.
      //
      // The claims are read from the status row, which the node wrote
      // before any service ran and no service removes: a state without the
      // row is one the node never makes, and the write is refused there,
      // not passed.
      //
      // The first block is not held to it: no claim is in office, and the
      // claims of its change name code of a list the node writes where the
      // block ends. The Rust node's `check_claimed_code_stays`
      // (rust/node/psinode-native/src/native_functions.rs).
      void checkClaimedCodeStays(TransactionContext& ctx, std::span<const char> key)
      {
         using namespace consensusChange;
         if (key.size() < sizeof(NativeTableNum))
            return;
         const auto table = nativeTableOf(key);
         if (table != codeTable && table != codeByHashTable)
            return;
         auto& bc = ctx.blockContext;
         if (bc.isGenesisBlock)
            return;
         auto status = bc.db.kvGet<StatusRow>(StatusRow::db, statusKey());
         check(status.has_value(), Cause::argument, noStatusRow);
         check(claimsAreHeld(bc.db, status->consensus.current) &&
                   (!status->consensus.next ||
                    claimsAreHeld(bc.db, status->consensus.next->consensus)),
               Cause::argument, serviceOfAClaim);
      }

      // An account whose primary is 0 is no account (gofractally/psibase#3374): the
      // numbers 0 to 255. The primary is the number with its lowest 8 bits made zero
      // (AccountNumber::base). No name's spelling is one of these numbers; 1 to 255 have
      // a text all the same, the sub-numbers of the null primary (#aaaaaaaaaaaaa+1 to
      // #aaaaaaaaaaaaa+255). No block and no state delta leaves a code row of one: a put
      // of one in a block is refused (verifyCodeRow), and so is a row of one in a state
      // delta (verifyNativeRowOfDelta), each after the row's key is held to its account.
      // A snapshot's rows are not held one by one: the signed hash of the whole state
      // stands for them (gofractally/psibase#3379).
      // `value` is a CodeRow whose format was checked.
      //
      // (A node's own services, verifySubjectiveCodeRow as a put to nativeSubjective
      // calls it, are not held to this: they are in no block and no rule between nodes
      // is about them.)
      void verifyCodeRowAccount(std::span<const char> value)
      {
         const AccountNumber account = psio::pssz_view<CodeRow>(value).codeNum();
         check(account.base().value != 0, Cause::argument,
               "CodeRow is of no account: the primary of its account is 0");
      }

      void verifyCodeRow(TransactionContext&               ctx,
                         std::span<const char>                key,
                         std::span<const char>                value,
                         std::optional<std::span<const char>> oldValue)
      {
         check(psio::validate_strict<CodeRow>(psio::pssz{}, value).ok(), Cause::argument, "CodeRow has invalid format");
         auto code      = psio::pssz_view<CodeRow>(value);
         bool oldIsAuth = false;
         if (oldValue)
         {
            auto oldCode = psio::pssz_view<CodeRow>(*oldValue);
            if (oldCode.flags() & CodeRow::isVerify)
            {
               oldIsAuth = true;
            }
            //ctx.incCode(oldCode.codeHash(), oldCode.vmType(), oldCode.vmVersion(), -1);
         }
         bool isAuth = code.flags() & CodeRow::isVerify;
         // (whether the code under a producer's claim stays is asked after
         // the row is written: checkClaimedCodeStays)
         if (oldIsAuth || isAuth)
         {
            ctx.blockContext.modifiedAuthAccounts.insert(code.codeNum());
         }
         //ctx.incCode(code.codeHash(), code.vmType(), code.vmVersion(), 1);
         auto expected_key = psio::to_key(codeKey(code.codeNum()));
         check(key.size() == expected_key.size() &&
                   !std::memcmp(key.data(), expected_key.data(), key.size()),
               Cause::argument, "CodeRow has incorrect key");
         verifyCodeRowAccount(value);
      }

      void verifyRemoveCodeRow(TransactionContext& ctx,
                               std::span<const char>  key,
                               std::span<const char>  value)
      {
         auto code = psio::pssz_view<CodeRow>(value);
         if (code.flags() & CodeRow::isVerify)
         {
            ctx.blockContext.modifiedAuthAccounts.insert(code.codeNum());
         }
         //ctx.incCode(code.codeHash(), code.vmType(), code.vmVersion(), -1);
      }

      void verifyCodeByHashRow(std::span<const char> key, std::span<const char> value)
      {
         check(psio::validate_strict<CodeByHashRow>(psio::pssz{}, value).ok(),
               Cause::argument, "CodeByHashRow has invalid format");
         // TODO: use a view here instead of unpacking to a rich object
         auto code =
             psio::from_pssz<CodeByHashRow>(psio::trusted{value});
         auto codeHash = sha256(code.code.data(), code.code.size());
         check(code.codeHash == codeHash, Cause::argument, "CodeByHashRow has incorrect codeHash");
         auto expected_key = psio::to_key(code.key());
         check(key.size() == expected_key.size() &&
                   !memcmp(key.data(), expected_key.data(), key.size()),
               Cause::argument, "CodeByHashRow has incorrect key");
      }

      // A code row is being written: service code must pass the chain's
      // admission rule now, or the write (and the transaction) fails. See
      // TransactionContext::admitCode.
      // `local`: the row belongs to the node (a node-local service), not to
      // the chain, so the host functions of local services may be imported.
      void admitStoredCode(TransactionContext&   context,
                           std::span<const char> key,
                           std::span<const char> value,
                           bool                  local)
      {
         NativeTableNum table;
         if (key.size() < sizeof(table))
            return;
         table = nativeTableOf(key);
         if (table != codeByHashTable)
            return;
         auto code = psio::pssz_view<CodeByHashRow>(
             value);
         // Every code row holds one Brotli stream that inflates to exactly
         // the size stated for it (doc/consensus/claims.md, section 5); a
         // module the chain runs (vmType 0) is then held to the admission
         // rule.
         std::span<const char> stream = psio::bytes(code.code());
         const auto            module = storedCodeModule(
             {reinterpret_cast<const std::uint8_t*>(stream.data()), stream.size()},
             code.inflatedSize());
         if (code.vmType() != 0)
            return;
         // The caller counts this write as database time. What admitCode
         // does unbilled (compiling) is no more database time than it is
         // billed time.
         const auto billed = context.getBillableTime();
         const auto start  = std::chrono::steady_clock::now();
         context.admitCode(code.codeHash(),
                           {reinterpret_cast<const char*>(module.data()), module.size()},
                           code.vmVersion(), local);
         context.databaseTime -= (std::chrono::steady_clock::now() - start) -
                                 (context.getBillableTime() - billed);
      }

      void verifyRemoveCodeByHashRow(TransactionContext& ctx,
                                     std::span<const char>  key,
                                     std::span<const char>  value)
      {
         auto code = psio::pssz_view<CodeByHashRow>(value);
         ctx.blockContext.removedCode.insert(
             codeByHashKey(code.codeHash(), code.vmType(), code.vmVersion()));
      }

      void verifyConfigRow(std::span<const char> key, std::span<const char> value)
      {
         check(psio::validate_strict<ConfigRow>(psio::pssz{}, value).ok(),
               Cause::argument, "ConfigRow has invalid format");
         auto row = psio::from_pssz<ConfigRow>(psio::trusted{value});
         auto expected_key = psio::to_key(row.key());
         check(key.size() == expected_key.size() &&
                   !memcmp(key.data(), expected_key.data(), key.size()),
               Cause::argument, "ConfigRow has incorrect key");

         // Both of these are on the conservative side for the storage engine. The actual
         // max values are odd.
         check(row.maxKeySize <= 128, Cause::argument, "maxKeySize too big for the storage engine");
         check(row.maxValueSize <= (15 << 20), Cause::argument, "maxValueSize too big for the storage engine");
         // A block is sent to peers as one message, which they refuse above
         // 16 MiB; a block may run over maxBlockSize by its subjective data
         // and header.
         check(row.maxBlockSize >= 1024, Cause::argument, "maxBlockSize too small to make progress");
         check(row.maxBlockSize <= (8 << 20), Cause::argument, "maxBlockSize too big to send to peers");
         // A node keeps a block's events, of every kind together, in one
         // buffer whose offsets are 32 bits, reserved for every event at
         // its largest (about 2.6 KB): 2^20 events is 2.7 GB of address
         // space for a block's buffer, of which only what is emitted is
         // ever memory. (The count itself is not the bound any more: a
         // block of more than 65536 events is indexed with 32 bits.)
         check(std::uint64_t{row.maxUiEvents} + row.maxHistoryEvents <= (1u << 20),
               Cause::argument, "maxUiEvents and maxHistoryEvents too big");
         // The limits on calls (gofractally/psibase#2409): no deeper than
         // a trace can be encoded, and no lower than the transaction that
         // sets them again needs, whoever writes the row.
         if (auto error = row.callLimitsError())
            fail(Cause::argument, error);
      }

      void verifyWasmConfigRow(NativeTableNum     table,
                               std::span<const char> key,
                               std::span<const char> value)
      {
         // The row's form, its key and what limits its table may hold
         // (limitsRefusal), here as the refusal of a row that a service
         // writes or a state delta gives: the argument's. An unusable
         // execution policy is refused while the privileged write can
         // still fail, rather than accepting a row that prevents its
         // repair.
         if (auto words = wasmConfigRowRefusal(table, key, value))
            fail(Cause::argument, *words);
      }

      void verifyNotifyTableRow(std::span<const char> key, std::span<const char> value)
      {
         // The notifyTable is only processed subjectively
      }

      void verifySubjectiveNotifyTableRow(Database&          db,
                                          std::span<const char> key,
                                          std::span<const char> value)
      {
         // The notifyTable is only processed subjectively
         if (psio::validate_pssz<NotifyRow>(value).ok())
         {
            auto row =
                psio::pssz_view<NotifyRow>(value);
            if (row.type() == NotifyType::nextTransaction)
            {
               db.setCallbackFlags(DatabaseCallbacks::nextTransactionFlag);
            }
         }
      }

      void verifySubjectiveCodeRow(std::span<const char> key, std::span<const char> value)
      {
         check(psio::validate_strict<CodeRow>(psio::pssz{}, value).ok(), Cause::argument, "CodeRow has invalid format");
         auto code         = psio::pssz_view<CodeRow>(value);
         auto expected_key = psio::to_key(codeKey(code.codeNum()));
         check(key.size() == expected_key.size() &&
                   !std::memcmp(key.data(), expected_key.data(), key.size()),
               Cause::argument, "CodeRow has incorrect key");
      }

      void verifySubjectiveRunTableRow(Database&          db,
                                       std::span<const char> key,
                                       std::span<const char> value)
      {
         // The runTable is only processed subjectively
         if (psio::validate_pssz<RunRow>(value).ok())
         {
            db.setCallbackFlags(DatabaseCallbacks::runQueueFlag);
         }
      }

      // Usage metering (gofractally/psibase#2270): the identity whose
      // request, message or run is executing is remembered as the origin of
      // a run it posts, in memory, keyed by the run's id, until the row is
      // removed. Nothing is written for it. The write may belong to a
      // subjective transaction that is retried or abandoned; remembering
      // an origin for a run that never exists costs one map entry.
      std::optional<std::uint64_t> runIdOfKey(std::span<const char> key)
      {
         static const auto prefix = psio::to_key(runPrefix());
         if (key.size() != prefix.size() + 8 ||
             std::memcmp(key.data(), prefix.data(), prefix.size()) != 0)
            return {};
         std::uint64_t id = 0;
         for (std::size_t i = 0; i < 8; ++i)
            id = (id << 8) | static_cast<unsigned char>(key[prefix.size() + i]);
         return id;
      }

      void noteRunPosted(TransactionContext& tc, std::span<const char> key)
      {
         auto& bc    = tc.blockContext;
         auto  meter = bc.systemContext.usage.get();
         if (!meter || !meter->enabled())
            return;
         if (auto id = runIdOfKey(key))
            meter->setRunOrigin(*id, bc.usage ? bc.usage : meter->node());
      }

      void noteRunRemoved(TransactionContext& tc, std::span<const char> key)
      {
         auto meter = tc.blockContext.systemContext.usage.get();
         if (!meter || !meter->enabled())
            return;
         if (auto id = runIdOfKey(key))
            meter->clearRunOrigin(*id);
      }

      void verifyScheduledSnapshotRow(std::span<const char> key, std::span<const char> value)
      {
         check(psio::validate_strict<ScheduledSnapshotRow>(psio::pssz{}, value).ok(),
               Cause::argument, "ScheduledSnapshotRow has invalid format");
         auto row = psio::from_pssz<ScheduledSnapshotRow>(
             psio::trusted{value});
         auto expected_key = psio::to_key(row.key());
         check(key.size() == expected_key.size() &&
                   !memcmp(key.data(), expected_key.data(), key.size()),
               Cause::argument, "ScheduledSnapshotRow has incorrect key");
      }

      // A row of an account's further code entries (native table 34,
      // gofractally/psibase#3374): `value` under `key` is held to the
      // table's canonical form, whoever writes it, in a block and in a
      // delta a joiner applies. The rule and the text of each refusal are
      // the common library's (codeEntriesRowRefusal in nativeTables.hpp),
      // the one check. The node gives no kind and no hash any meaning.
      // The Rust node: verify_code_entries_row.
      void verifyCodeEntriesRow(std::span<const char> key, std::span<const char> value)
      {
         if (auto refusal = codeEntriesRowRefusal(key, value))
            fail(Cause::argument, to_string(*refusal));
      }

      void verifySocketRow(TransactionContext& tc, std::span<const char> key, std::span<const char> value)
      {
         auto existing = tc.blockContext.db.kvGetRaw(DbId::nativeSession, key);
         if (!existing)
            fail(Cause::argument, "Cannot write a new socket");
         auto old = psio::pssz_view<SocketRow>(
             std::span<const char>{*existing});
         check(psio::validate_strict<SocketRow>(psio::pssz{}, value).ok(),
               Cause::argument, "SocketRow has invalid format");
         auto row =
             psio::pssz_view<SocketRow>(value);
         if (old.fd() != row.fd())
            fail(Cause::argument, "SocketRow has incorrect key");

         if (auto oldInfo = get_if<WebSocketInfo>(old.info()))
         {
            if (auto newInfo = get_if<P2PSocketInfo>(row.info()))
            {
               if (oldInfo->endpoint() == newInfo->endpoint() && oldInfo->tls() == newInfo->tls())
               {
                  auto err = tc.blockContext.db.socketEnableP2P(
                      row.fd(), *tc.blockContext.systemContext.sockets, tc.ownedSockets);
                  if (err != 0)
                     fail(Cause::refused, "Socket cannot enable P2P: " + std::to_string(err));
                  return;
               }
            }
         }
         if (old.info() != row.info())
         {
            fail(Cause::argument, "Invalid update to SocketRow");
         }
      }

      void verifyEnvRow(std::span<const char> key, std::span<const char> value)
      {
         // Native doesn't do anything with the env table.
      }

      void verifyHostConfigRow(TransactionContext& context,
                               std::span<const char>  key,
                               std::span<const char>  value)
      {
         check(psio::validate_pssz<HostConfigRow>(value).ok(),
               Cause::argument, "HostConfigRow has invalid format");
         auto expected_key = psio::to_key(hostConfigKey());
         check(key.size() == expected_key.size() &&
                   !memcmp(key.data(), expected_key.data(), key.size()),
               Cause::argument, "HostConfigRow has incorrect key");
         if (auto* callbacks = context.blockContext.systemContext.sharedDatabase.getCallbacks())
         {
            if (callbacks->validateHostConfig)
            {
               callbacks->validateHostConfig(value);
            }
         }
         context.blockContext.db.setCallbackFlags(DatabaseCallbacks::hostConfigFlag);
      }

      void verifyPendingShutdownRow(TransactionContext& context,
                                    std::span<const char>  key,
                                    std::span<const char>  value)
      {
         check(psio::validate_pssz<PendingShutdownRow>(value).ok(),
               Cause::argument, "PendingShutdownRow has invalid format");
         auto expected_key = psio::to_key(pendingShutdownKey());
         check(key.size() == expected_key.size() &&
                   !memcmp(key.data(), expected_key.data(), key.size()),
               Cause::argument, "PendingShutdownRow has incorrect key");
         context.blockContext.db.setCallbackFlags(DatabaseCallbacks::shutdownFlag);
      }

      void verifyTimerRow(Database& db, std::span<const char> key, std::span<const char> value)
      {
         if (psio::validate_pssz<TimerRow>(value).ok())
         {
            db.setCallbackFlags(DatabaseCallbacks::runQueueFlag);
         }
      }

      // THE ROW OF THE CLAIM GAS RECORD (native table 32,
      // doc/consensus/claims-build.md, 4.2) that `value` under `key` is:
      // its bytes exactly a packing of the row (G1), its key the table's
      // one key (G2). The Rust node's `verify_claim_gas_row`, and its two
      // texts.
      ClaimGasRow verifyClaimGasRow(std::span<const char> key, std::span<const char> value)
      {
         check(psio::validate_strict<ClaimGasRow>(psio::pssz{}, value).ok(), Cause::argument,
               claimGasRowFormat);
         auto row          = psio::from_pssz<ClaimGasRow>(psio::trusted{value});
         auto expected_key = psio::to_key(ClaimGasRow::key());
         check(key.size() == expected_key.size() &&
                   !std::memcmp(key.data(), expected_key.data(), key.size()),
               Cause::argument, claimGasRowKey);
         return row;
      }

      // The record a chain is held to whose row of the claim gas record is
      // `row`: the default record where it has none. A row that is no row
      // of the table is one no put and no delta leaves (each is held to
      // the row's form): it is the node's own failure and no refusal of
      // what a service did. (The Rust node says `row does not decode: `
      // and its reader's words.)
      claim_gas::Record claimGasRecordOf(std::optional<std::span<const char>> row)
      {
         if (!row)
            return claim_gas::defaultRecord;
         check(psio::validate_strict<ClaimGasRow>(psio::pssz{}, *row).ok(),
               "row does not decode: the row of the claim gas record is no ClaimGasRow");
         return psio::from_pssz<ClaimGasRow>(psio::trusted{*row}).record();
      }

      // G6 (doc/consensus/claims-build.md, 4.2): whether the transaction a
      // context runs may make the put that changes the claim gas pair to
      // `put`. It has a claim, and its own proofs are accepted under the
      // pair it writes as they were under the pair in force, by what the
      // check of its proofs left: the runs are not made again (the
      // library's claim_gas::changedBy). A run that is no transaction
      // whose proofs were checked changes no pair.
      //
      // The rule refuses for four things, in this order: the transaction
      // has no claim; its budget does not cover its setups under the pair
      // written; one of its runs is over what that leaves; its runs
      // together are. The first two need no run: a node that ran no code
      // of the transaction's claims asks those two (ProofsOf::notRun), by
      // the same function, with runs that used nothing; the last two it
      // takes on the producers' word. The Rust node's
      // `claim_gas_changed_by`.
      void claimGasChangedBy(claim_gas::Pair put, const ProofsOf& proofs)
      {
         std::optional<claim_gas::NotWritten> answer;
         switch (proofs.kind)
         {
            case ProofsOf::notJudged:
               return;
            case ProofsOf::unchecked:
               answer = claim_gas::NotWritten{.kind = claim_gas::NotWritten::noClaim};
               break;
            case ProofsOf::checked:
               answer = claim_gas::changedBy(put, proofs.budget, proofs.runs);
               break;
            case ProofsOf::notRun:
               answer = claim_gas::changedBy(put, proofs.budget,
                                             std::vector<claim_gas::Run>(proofs.claims));
               break;
         }
         if (answer)
            fail(Cause::argument, to_string(*answer));
      }

      void verifyWriteConstrained(TransactionContext&               context,
                                  std::span<const char>                key,
                                  std::span<const char>                value,
                                  std::optional<std::span<const char>> existing)
      {
         NativeTableNum table;
         check(key.size() >= sizeof(table), Cause::argument, "Unrecognized key in nativeConstrained");
         table = nativeTableOf(key);
         if (table == statusTable)
         {
            verifyStatusRow(key, value, existing);
            verifyStatusChange(context, value, existing);
         }
         else if (table == codeTable)
            verifyCodeRow(context, key, value, existing);
         else if (table == codeByHashTable)
            verifyCodeByHashRow(key, value);
         else if (table == configTable)
            verifyConfigRow(key, value);
         else if (table == transactionWasmConfigTable || table == proofWasmConfigTable)
            verifyWasmConfigRow(table, key, value);
         else if (table == notifyTable)
            verifyNotifyTableRow(key, value);
         else if (table == scheduledSnapshotTable)
            verifyScheduledSnapshotRow(key, value);
         else if (table == indexConfigTable)
         {
            if (auto refusal = indexConfigRowRefusal(key, value))
               fail(Cause::argument, *refusal);
         }
         else if (table == claimGasTable)
         {
            verifyClaimGasPut(key, value, existing, context.blockContext.current.header.blockNum);
            // G6, after G5 and like it before the put's condition is
            // looked at: a put whose pair differs from the record there is
            // held to the proofs of the transaction that makes it.
            const auto put = psio::from_pssz<ClaimGasRow>(psio::trusted{value}).record();
            if (!(put.current == claimGasRecordOf(existing).current))
               claimGasChangedBy(put.current, context.proofs);
         }
         else if (table == codeEntryTable)
            verifyCodeEntriesRow(key, value);
         else
            fail(Cause::argument, "Unrecognized key in nativeConstrained");
      }

      // Who may write or remove the MarkedOutletRow, the row that turns
      // the hand-off of marked UI events on and off
      // (gofractally/psibase#2856). It is taken from the code of the local
      // service x-notify only: any local service that is privileged can
      // hold a handle to nativeSubjective, and a chain service that has
      // the name is not the node's x-notify.
      void checkMarkedOutletWriter(AccountNumber writer, bool writerIsLocal)
      {
         check(writerIsLocal && writer == AccountNumber{"x-notify"},
               "Only x-notify may turn the hand-off of marked events on or off");
      }

      // This node has no outlet (gofractally/psibase#2857): the row is
      // held to the rule of the node that has one, stored, and never read.
      void verifyMarkedOutletRow(AccountNumber         writer,
                                 bool                  writerIsLocal,
                                 std::span<const char> key,
                                 std::span<const char> value)
      {
         checkMarkedOutletWriter(writer, writerIsLocal);
         check(psio::validate_strict<MarkedOutletRow>(psio::pssz{}, value).ok(), Cause::argument,
               "MarkedOutletRow has invalid format");
         auto expected_key = psio::to_key(markedOutletKey());
         check(key.size() == expected_key.size() &&
                   !std::memcmp(key.data(), expected_key.data(), key.size()),
               Cause::argument, "MarkedOutletRow has incorrect key");
      }

      // A write to nativeSubjective by the service whose code is `writer`
      // (`writerIsLocal`: the node's own code, not the chain's).
      void verifyWriteSubjective(Database&             db,
                                 AccountNumber         writer,
                                 bool                  writerIsLocal,
                                 std::span<const char> key,
                                 std::span<const char> value)
      {
         NativeTableNum table;
         check(key.size() >= sizeof(table), Cause::argument, "Unrecognized key in nativeSubjective");
         table = nativeTableOf(key);
         if (table == notifyTable)
            verifySubjectiveNotifyTableRow(db, key, value);
         else if (table == codeTable)
            verifySubjectiveCodeRow(key, value);
         else if (table == codeByHashTable)
            verifyCodeByHashRow(key, value);
         else if (table == runTable)
            verifySubjectiveRunTableRow(db, key, value);
         else if (table == markedOutletTable)
            verifyMarkedOutletRow(writer, writerIsLocal, key, value);
         else
            fail(Cause::argument, "Unrecognized key in nativeSubjective");
      }

      // A removal from nativeSubjective. The one row whose removal a node
      // acts on is the MarkedOutletRow: taking it away turns the hand-off
      // off, and is its writer's alone.
      void verifyRemoveSubjective(AccountNumber         writer,
                                  bool                  writerIsLocal,
                                  std::span<const char> key)
      {
         if (key.size() >= sizeof(NativeTableNum) && nativeTableOf(key) == markedOutletTable)
            checkMarkedOutletWriter(writer, writerIsLocal);
      }

      // Usage metering (gofractally/psibase#2270): SocketIdentityRow is a
      // message, not a row. A local service (x-http) writes it once it has
      // verified the login token of the request on socket `fd`; from then
      // on that request is charged to the account instead of the client's
      // address: its socket (the request's counts, the reply, a websocket
      // it becomes) and, if this context is serving that request, the runs
      // it posts. Nothing is stored.
      void applySocketIdentity(TransactionContext& tc,
                               std::span<const char> key,
                               std::span<const char> value)
      {
         check(psio::validate_strict<SocketIdentityRow>(psio::pssz{}, value).ok(),
               "SocketIdentityRow has invalid format");
         auto row      = psio::from_pssz<SocketIdentityRow>(psio::trusted{value});
         auto expected = psio::to_key(row.key());
         check(key.size() == expected.size() &&
                   !std::memcmp(key.data(), expected.data(), key.size()),
               "SocketIdentityRow has incorrect key");
         auto& bc    = tc.blockContext;
         auto  meter = bc.systemContext.usage.get();
         if (!meter || !meter->enabled())
            return;
         bool hasAccount = row.account != AccountNumber{};
         bool hasHost    = row.host != AccountNumber{};
         check(hasAccount || hasHost || !row.visitor.empty(),
               "SocketIdentityRow names nobody");
         auto identity = hasAccount ? UsageIdentity::account(row.account)
                         : hasHost  ? UsageIdentity::host(row.host)
                                    : UsageIdentity::visitor(row.visitor);
         check(isValid(identity), "SocketIdentityRow does not name an account");
         check(row.visitor.empty() ||
                   (!hasAccount && isValid(UsageIdentity::visitor(row.visitor))),
               "SocketIdentityRow does not name a visitor");
         auto socket = bc.systemContext.sockets->get(row.fd);
         if (!socket)
            return;
         auto previous = socket->usage();
         // A peer connection stays a peer's, whoever the peer logged in as
         if (previous && previous->identity.kind == UsageKind::peer)
            return;
         auto record = meter->find(identity);
         // No session: the request stays the address's and is the host's too
         if (!hasAccount)
         {
            if (!previous || previous->combined())
               return;
            record = meter->together(previous, record);
            if (hasHost && !row.visitor.empty())
               record = meter->together(record,
                                        meter->find(UsageIdentity::visitor(row.visitor)));
         }
         socket->setUsage(record);
         // Only the context that serves this socket's request changes with it
         if (bc.usage && bc.usage == previous)
            bc.usage = record;
      }

      // Returns false if the write was consumed and must not be stored.
      bool verifyWriteSession(NativeFunctions&      self,
                              std::span<const char> key,
                              std::span<const char> value)
      {
         auto& context = self.transactionContext;
         NativeTableNum table;
         check(key.size() >= sizeof(table), Cause::argument, "Unrecognized key in nativeSession");
         table = nativeTableOf(key);
         if (table == socketTable)
            verifySocketRow(context, key, value);
         else if (table == envTable)
            verifyEnvRow(key, value);
         else if (table == hostConfigTable)
            verifyHostConfigRow(context, key, value);
         else if (table == pendingShutdownTable)
            verifyPendingShutdownRow(context, key, value);
         else if (table == timerTable)
            verifyTimerRow(context.blockContext.db, key, value);
         else if (table == socketIdentityTable)
         {
            // Whose a socket's requests are: taken from x-http's code only
            checkSocketIdentityWriter(self.code.codeNum,
                                      (self.code.flags & ExecutionContext::isLocal) != 0);
            applySocketIdentity(context, key, value);
            return false;
         }
         else if (table == runOriginTable)
         {
            // A run posted for an account: taken from x-run's code only
            applyRunOrigin(context.blockContext.systemContext.usage.get(),
                           context.blockContext.db, self.code.codeNum,
                           (self.code.flags & ExecutionContext::isLocal) != 0, key, value);
            return false;
         }
         else if (table == adminSocketTable)
         {
            // A request said to be an admin's: taken from x-admin's code
            // only. A message: checked and dropped.
            check((self.code.flags & ExecutionContext::isLocal) != 0 &&
                      self.code.codeNum == AccountNumber{"x-admin"},
                  "Only x-admin may say that a request is an admin's");
            check(psio::validate_strict<AdminSocketRow>(psio::pssz{}, value).ok(),
                  "AdminSocketRow has invalid format");
            return false;
         }
         else
            fail(Cause::argument, "Unrecognized key in nativeSession");
         return true;
      }

      // The tables of `native` a service writes: the ones
      // verifyWriteConstrained has a check for. Every other table is the
      // node's alone (the rows of the commits to delta sets, 25 and 26:
      // doc/consensus/delta-set-attestation.md, section 9) or is not a
      // table of this database: a service neither puts nor removes there.
      // An account's row of code entries (34) is put and removed by a
      // service: an account with no entry has no row. The row of the
      // claim gas record (32) is put by a service and removed by nothing
      // (verifyRemoveConstrained, verifyNativeRemovalOfDelta).
      bool serviceWrittenNativeTable(NativeTableNum table)
      {
         return table == statusTable || table == codeTable || table == codeByHashTable ||
                table == configTable || table == transactionWasmConfigTable ||
                table == proofWasmConfigTable || table == notifyTable ||
                table == scheduledSnapshotTable || table == indexConfigTable ||
                table == claimGasTable || table == codeEntryTable;
      }

      // The removal of a row of `native` (of a key with no row nothing is
      // asked, and nothing is removed). A table a service does not write
      // is refused as a put there is: this looked at the code tables
      // only, so a service holding a write handle to `native` could
      // remove a row the node alone writes.
      void verifyRemoveConstrained(TransactionContext& context,
                                   std::span<const char>  key,
                                   std::span<const char>  value)
      {
         NativeTableNum table;
         check(key.size() >= sizeof(table), Cause::argument, "Unrecognized key in nativeConstrained");
         table = nativeTableOf(key);
         check(serviceWrittenNativeTable(table), Cause::argument, "Unrecognized key in nativeConstrained");
         // A chain that has set its pair does not fall back to the default
         // record (doc/consensus/claims-build.md, 4.2).
         check(table != claimGasTable, Cause::argument, claimGasRowRemoved);
         if (table == codeTable)
            verifyRemoveCodeRow(context, key, value);
         else if (table == codeByHashTable)
            verifyRemoveCodeByHashRow(context, key, value);
      }

      uint32_t clearResult(NativeFunctions& self)
      {
         self.result_value.clear();
         return -1;
      }

      uint32_t setResult(NativeFunctions& self, std::vector<char> result)
      {
         self.result_value = std::move(result);
         return self.result_value.size();
      }

      uint32_t setResult(NativeFunctions& self, const std::optional<std::span<const char>>& o)
      {
         if (!o)
            return clearResult(self);
         self.result_value.assign(o->begin(), o->end());
         return self.result_value.size();
      }

   }  // namespace

   namespace
   {
      // The rows of `native` the node alone writes (the commits to delta
      // sets and what is attested, doc/consensus/delta-set-attestation.md,
      // section 9): no service puts them, so no write in a block checks
      // them. They are checked where they come as a peer's bytes.
      void verifyDeltaCommitRow(std::span<const char> key, std::span<const char> value)
      {
         check(psio::validate_strict<DeltaCommitRow>(psio::pssz{}, value).ok(),
               Cause::argument, "DeltaCommitRow has invalid format");
         auto row          = psio::from_pssz<DeltaCommitRow>(psio::trusted{value});
         auto expected_key = psio::to_key(row.key());
         check(key.size() == expected_key.size() &&
                   !std::memcmp(key.data(), expected_key.data(), key.size()),
               Cause::argument, "DeltaCommitRow has incorrect key");
      }

      void verifyDeltaAttestRow(std::span<const char> key, std::span<const char> value)
      {
         check(psio::validate_strict<DeltaAttestRow>(psio::pssz{}, value).ok(),
               Cause::argument, "DeltaAttestRow has invalid format");
         auto expected_key = psio::to_key(deltaAttestKey());
         check(key.size() == expected_key.size() &&
                   !std::memcmp(key.data(), expected_key.data(), key.size()),
               Cause::argument, "DeltaAttestRow has incorrect key");
      }

      // A row of the record of recent blocks (table 30,
      // doc/consensus/claims-build.md, 2.2), which the node alone writes
      // at the end of a block: its form, its key, and that the block its
      // id names is one that writes the row's slot. An id begins with its
      // block's number, most significant byte first; no block has a
      // number under the chain's first.
      void verifyRecentBlockRow(std::span<const char> key, std::span<const char> value)
      {
         check(psio::validate_strict<RecentBlockRow>(psio::pssz{}, value).ok(),
               Cause::argument, "RecentBlockRow has invalid format");
         auto row          = psio::from_pssz<RecentBlockRow>(psio::trusted{value});
         auto expected_key = psio::to_key(row.key());
         check(key.size() == expected_key.size() &&
                   !std::memcmp(key.data(), expected_key.data(), key.size()),
               Cause::argument, "RecentBlockRow has incorrect key");
         std::uint32_t num = 0;
         for (std::size_t i = 0; i < sizeof(num); ++i)
            num = (num << 8) | row.blockId[i];
         const auto slots = recentBlockSlots(num);
         check(num >= firstBlock &&
                   (row.slot == slots.recent || slots.old == std::optional{row.slot}),
               Cause::argument, "RecentBlockRow's block does not write its slot");
      }
   }  // namespace

   namespace
   {
      // A row of the deployment tree (native table 33) that a state delta
      // carries, or its removal (no value): held to its form by its key
      // and its bytes alone (doc/consensus/deployment-directory.md, 7.2;
      // deployment::validate, whose text this throws). The tree's rows
      // are the node's own in a block (a service neither puts nor removes
      // one: serviceWrittenNativeTable), and travel in a delta with the
      // code rows and the rows of code entries they are made from. A row
      // is removed where a leaf goes or a fork is taken out.
      void verifyDeploymentRow(std::span<const char>                key,
                               std::optional<std::span<const char>> value)
      {
         try
         {
            deployment::validate(key, value);
         }
         catch (const deployment::Refusal& e)
         {
            fail(Cause::argument, e.what());
         }
      }
   }  // namespace

   // A service's put of the row of the claim gas record
   // (NativeFunctions.hpp). In this order: the row's form (G1) and its
   // key (G2); then the record's own rule, which is the library's
   // (claim_gas::written, G3 to G5).
   void verifyClaimGasPut(std::span<const char>                key,
                          std::span<const char>                value,
                          std::optional<std::span<const char>> existing,
                          BlockNum                             block)
   {
      const auto row = verifyClaimGasRow(key, value);
      // (the key is the table's one key: `existing` is the record's row)
      const auto before = claimGasRecordOf(existing);
      if (auto refusal = claim_gas::written(before, row.record(), block))
         fail(Cause::argument, to_string(*refusal));
   }

   claim_gas::Record claimGasRecord(Database& database)
   {
      const auto key = psio::to_key(ClaimGasRow::key());
      return claimGasRecordOf(database.kvGetRaw(ClaimGasRow::db, key));
   }

   // A row of `native` that reaches the store without a block that writes
   // it (NativeFunctions.hpp). The tables are those of
   // verifyWriteConstrained and the three the node alone writes; each is
   // held to the write check of its table, whose text this throws as it
   // is. Of the code table that is the form, the key and that the row is
   // of an account (what verifyCodeRow adds beside those needs the block:
   // which auth services it changed).
   void verifyNativeRowOfDelta(std::span<const char> key, std::span<const char> value)
   {
      NativeTableNum table;
      check(key.size() >= sizeof(table), Cause::argument, "Unrecognized key in nativeConstrained");
      table = nativeTableOf(key);
      if (table == statusTable)
         verifyStatusRow(key, value, std::nullopt);
      else if (table == codeTable)
      {
         verifySubjectiveCodeRow(key, value);
         verifyCodeRowAccount(value);
      }
      else if (table == codeByHashTable)
      {
         verifyCodeByHashRow(key, value);
         // The stored-code rule, as a write in a block holds a row to it:
         // the size within the limit, one Brotli stream, and that stream
         // inflating to exactly the size. The module is not kept: nothing
         // is admitted here.
         auto                  code   = psio::pssz_view<CodeByHashRow>(value);
         std::span<const char> stream = psio::bytes(code.code());
         storedCodeModule({reinterpret_cast<const std::uint8_t*>(stream.data()), stream.size()},
                          code.inflatedSize());
      }
      else if (table == configTable)
         verifyConfigRow(key, value);
      else if (table == transactionWasmConfigTable || table == proofWasmConfigTable)
         verifyWasmConfigRow(table, key, value);
      else if (table == notifyTable)
         verifyNotifyTableRow(key, value);
      else if (table == scheduledSnapshotTable)
         verifyScheduledSnapshotRow(key, value);
      else if (table == indexConfigTable)
      {
         if (auto refusal = indexConfigRowRefusal(key, value))
            fail(Cause::argument, *refusal);
      }
      else if (table == deltaCommitTable)
         verifyDeltaCommitRow(key, value);
      else if (table == deltaAttestTable)
         verifyDeltaAttestRow(key, value);
      else if (table == recentBlockTable)
         verifyRecentBlockRow(key, value);
      else if (table == claimGasTable)
         // (the row alone is looked at: its form and its key. What a put
         // in a block is held to besides needs the row before and the
         // block, which a delta does not have.)
         verifyClaimGasRow(key, value);
      else if (table == codeEntryTable)
         verifyCodeEntriesRow(key, value);
      else if (table == deploymentTable)
         verifyDeploymentRow(key, value);
      else
         fail(Cause::argument, "Unrecognized key in nativeConstrained");
   }

   // (A row of the record of recent blocks is never removed: its table is
   // not among these. A row of the deployment tree is, where a leaf goes
   // or a fork is taken out: it is held to its key. The row of the claim
   // gas record is never removed either: no block removes it, so the
   // delta of no block has its removal.)
   void verifyNativeRemovalOfDelta(std::span<const char> key)
   {
      NativeTableNum table;
      check(key.size() >= sizeof(table), Cause::argument, "Unrecognized key in nativeConstrained");
      table = nativeTableOf(key);
      if (table == deploymentTable)
      {
         verifyDeploymentRow(key, std::nullopt);
         return;
      }
      check((serviceWrittenNativeTable(table) && table != claimGasTable) ||
                table == deltaCommitTable || table == deltaAttestTable,
            Cause::argument, "Unrecognized key in nativeConstrained");
   }

   // Every host function begins here (doc/consensus/host-api.md, sections
   // 1 and 4; rust/node/psinode-native/INDEX-THREADS.md, "Host calls"), in
   // the order of the Rust node's `Host::enter`:
   //
   // - While the instance's psibase_alloc runs for a host call of its own,
   //   any host call it makes but abortMessage fails, before any gas rule.
   // - A service that was told of an abort says what it tells its own
   //   caller and nothing else: abortMessage, and events for the user
   //   interface (emitEvent refuses the other kinds).
   // - An index service (DbMode::indexThread): a function it may not call
   //   fails the event; one it may call is paid in gas before anything of
   //   the call is looked at, and its bytes inside it (chargeBytes).
   //
   // And before all of these, A CALL TO THE NODE BY VERIFY CODE THAT IS
   // COUNTED (claimGas) is paid before the call is looked at: also one
   // the node then refuses, and one whose arguments lie outside the
   // caller's memory. Not an abort, which ends the run. Its bytes are
   // paid inside it (chargeCopied), once they are found inside the memory
   // (doc/consensus/claims-build.md, 4.1, "The node's calls"). Before
   // the call is paid, the pages the instance grew by since it last paid
   // for its pages are (4.1, "Memory").
   //
   // Nothing for any other execution: one test.
#define HOST_ENTERS(name)                                                                        \
   do                                                                                            \
   {                                                                                             \
      if (inAlloc || transactionContext.aborting || dbMode.indexThread || claimGas) [[unlikely]] \
      {                                                                                          \
         static constexpr index_gas::Rule rule = index_gas::rule(#name);                         \
         hostEnter(#name, rule);                                                                 \
      }                                                                                          \
   } while (false)

   void NativeFunctions::hostEnter(std::string_view name, index_gas::Rule rule)
   {
      const bool isAbort = name == "abortMessage";
      if (claimGas && !isAbort)
      {
         if (payGrownAtCall)
            payGrownAtCall(*this);
         claimCharge(claim_draws::call);
      }
      if (inAlloc && !isAbort)
         fail(Cause::refused, std::string(name) + " was called while psibase_alloc runs");
      if (!isAbort && name != "emitEvent")
         transactionContext.failIfAborting();
      if (dbMode.indexThread)
         indexEnter(name, rule);
   }

   void NativeFunctions::indexEnter(std::string_view name, index_gas::Rule rule)
   {
      if (rule.refused)
         fail(Cause::refused, name == "call"
                                  ? std::string("an index service cannot call another service")
                                  : "an index service cannot call " + std::string(name));
      chargeGas(rule.gas);
   }

   void NativeFunctions::chargeGas(std::uint64_t gas)
   {
      // A call the event cannot pay for takes all the gas that is left and
      // fails it. (An engine that counts no gas runs no event that states
      // any.)
      if (takeGas && !takeGas(*this, gas))
         fail(Cause::gas, "the event is out of gas");
   }

   void NativeFunctions::claimCharge(std::uint64_t gas)
   {
      // A run that has less has none from here on
      if (takeGas && !takeGas(*this, gas))
         failClaimRunOver();
   }

   void NativeFunctions::chargeCopied(std::uint64_t bytes)
   {
      if (claimGas) [[unlikely]]
      {
         std::uint64_t gas;
         if (__builtin_mul_overflow(bytes, claim_draws::byteCopied, &gas))
            gas = std::numeric_limits<std::uint64_t>::max();
         claimCharge(gas);
         return;
      }
      chargeBytes(bytes);
   }

   void NativeFunctions::chargeBytes(std::uint64_t bytes)
   {
      if (dbMode.indexThread) [[unlikely]]
      {
         std::uint64_t gas;
         if (__builtin_mul_overflow(bytes, index_gas::hostByte, &gas))
            gas = std::numeric_limits<std::uint64_t>::max();
         chargeGas(gas);
      }
   }

   std::span<char> NativeFunctions::bytesAt(std::uint32_t ptr, std::uint32_t len)
   {
      // Of no bytes nothing is handed over: the memory is not looked at
      if (len == 0 && !psizam_memory16)
         return {};
      check(callerMemory != nullptr, Cause::node,
            "the engine gives a host function no way to the caller's memory");
      const auto memory = callerMemory(*this);
      if (ptr > memory.size() || len > memory.size() - ptr)
         fail(Cause::argument, "host span is outside linear memory");
      return memory.subspan(ptr, len);
   }

   std::span<char> NativeFunctions::pointerAt(std::uint32_t ptr, std::uint32_t size)
   {
      check(callerMemory != nullptr, Cause::node,
            "the engine gives a host function no way to the caller's memory");
      const auto memory = callerMemory(*this);
      if (ptr > memory.size() || size > memory.size() - ptr)
         fail(Cause::argument, "host pointer is outside linear memory");
      return memory.subspan(ptr, size);
   }

   std::int64_t NativeFunctions::deliver(std::span<const char> bytes,
                                         std::size_t           full,
                                         std::uint32_t         dest,
                                         std::int32_t          destSize)
   {
      // Every size is below 2^31 (a value, a scan's result, a file read, a
      // return value are all bounded far below it): a returned number is
      // negative only where the call says so.
      if (destSize > 0)
      {
         const auto count = std::min(bytes.size(), static_cast<std::size_t>(destSize));
         chargeCopied(count);
         // The whole destination is the instance's, whatever is written
         auto room = bytesAt(dest, static_cast<std::uint32_t>(destSize));
         // (as memmove: what is delivered may be bytes of the same memory)
         if (count)
            std::memmove(room.data(), bytes.data(), count);
         return static_cast<std::int64_t>(full);
      }
      check(dest == 0, Cause::argument, "a destination is given with no size");
      // destSize is at least -2^31, whose negation is not an int32_t
      const std::size_t cap = destSize == 0 ? std::numeric_limits<std::size_t>::max()
                                            : static_cast<std::size_t>(-std::int64_t{destSize});
      const auto count = std::min(bytes.size(), cap);
      if (count == 0)
         return static_cast<std::int64_t>(full) << 32;
      chargeCopied(count);
      check(hasAlloc, Cause::alloc, "the service has no psibase_alloc");
      check(callerAlloc != nullptr && setRemainingStack != nullptr, Cause::node,
            "the engine gives a host function no way to the caller's psibase_alloc");
      // The export runs on what the caller has left of its stack less the
      // charge of a call, which is restored when it returns. It is not a
      // call between services: it does not count toward the depth of calls.
      const auto remaining = currentExecContext->remainingStack();
      check(remaining >= VMOptions::stack_usage_for_call, Cause::stack, "stack overflow");
      std::uint32_t ptr;
      {
         inAlloc      = true;
         auto restore = psibase::finally{[&]
                                         {
                                            inAlloc = false;
                                            setRemainingStack(*this, remaining);
                                         }};
         setRemainingStack(*this, remaining - VMOptions::stack_usage_for_call);
         ptr = callerAlloc(*this, static_cast<std::uint32_t>(count));
      }
      // The memory is looked up again: the export may have grown it
      check(callerMemory != nullptr, Cause::node,
            "the engine gives a host function no way to the caller's memory");
      const auto memory = callerMemory(*this);
      if (ptr > memory.size() || count > memory.size() - ptr)
         fail(Cause::alloc, "psibase_alloc returned a range outside the memory");
      std::memmove(memory.data() + ptr, bytes.data(), count);
      return (static_cast<std::int64_t>(full) << 32) | std::int64_t{ptr};
   }

   namespace
   {
      // The bytes of an answer from `offset` on: none past its end
      std::span<const char> fromOffset(std::span<const char> bytes, std::uint32_t offset)
      {
         return bytes.subspan(std::min<std::size_t>(offset, bytes.size()));
      }

      std::string_view text(std::span<const char> s)
      {
         return {s.data(), s.size()};
      }

      // Bytes as the text of an error: what is not UTF-8 is U+FFFD, one
      // for each longest run of bytes that begins a character and cannot
      // end it (the Rust node's String::from_utf8_lossy, which both nodes'
      // traces have).
      std::string lossyText(std::span<const char> bytes)
      {
         std::string out;
         out.reserve(bytes.size());
         const auto*       p = reinterpret_cast<const unsigned char*>(bytes.data());
         const std::size_t n = bytes.size();
         auto              in = [&](std::size_t at, unsigned lo, unsigned hi)
         { return at < n && p[at] >= lo && p[at] <= hi; };
         for (std::size_t i = 0; i < n;)
         {
            const unsigned b = p[i];
            // The length of the character here, or 0 and how many bytes
            // of one there are
            std::size_t whole = 0, part = 1;
            if (b < 0x80)
               whole = 1;
            else if (b >= 0xc2 && b <= 0xdf)
            {
               if (in(i + 1, 0x80, 0xbf))
                  whole = 2;
            }
            else if (b >= 0xe0 && b <= 0xef)
            {
               if (in(i + 1, b == 0xe0 ? 0xa0 : 0x80, b == 0xed ? 0x9f : 0xbf))
               {
                  if (in(i + 2, 0x80, 0xbf))
                     whole = 3;
                  else
                     part = 2;
               }
            }
            else if (b >= 0xf0 && b <= 0xf4)
            {
               if (in(i + 1, b == 0xf0 ? 0x90 : 0x80, b == 0xf4 ? 0x8f : 0xbf))
               {
                  if (!in(i + 2, 0x80, 0xbf))
                     part = 2;
                  else if (!in(i + 3, 0x80, 0xbf))
                     part = 3;
                  else
                     whole = 4;
               }
            }
            if (whole)
               out.append(reinterpret_cast<const char*>(p + i), whole);
            else
               out += "\xef\xbf\xbd";
            i += whole ? whole : part;
         }
         return out;
      }
   }  // namespace

   std::string serveRefusal(std::uint32_t cause, std::string_view text)
   {
      static constexpr char digits[] = "0123456789abcdef";
      auto                  hex      = [](std::string& out, std::string_view bytes)
      {
         for (unsigned char b : bytes)
         {
            out.push_back(digits[b >> 4]);
            out.push_back(digits[b & 0xf]);
         }
      };
      const std::string words = lossyText({text.data(), text.size()});
      std::string       out   = cause == 0 ? R"({"cause":"service",)" : R"({"cause":"node",)";
      out += R"("error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":")";
      if (cause == 0)
         hex(out, words);
      else
      {
         // The code as a u32, low byte first
         const char packed[4] = {static_cast<char>(cause), static_cast<char>(cause >> 8),
                                 static_cast<char>(cause >> 16), static_cast<char>(cause >> 24)};
         hex(out, {packed, 4});
      }
      out += R"("},"text":")";
      // A JSON string as serde_json writes one: the two-character escapes
      // it has, \u00xx for the other control characters, the rest as it
      // is.
      for (unsigned char c : words)
      {
         switch (c)
         {
            case '"':
               out += "\\\"";
               break;
            case '\\':
               out += "\\\\";
               break;
            case '\b':
               out += "\\b";
               break;
            case '\f':
               out += "\\f";
               break;
            case '\n':
               out += "\\n";
               break;
            case '\r':
               out += "\\r";
               break;
            case '\t':
               out += "\\t";
               break;
            default:
               if (c < 0x20)
               {
                  out += "\\u00";
                  out.push_back(digits[c >> 4]);
                  out.push_back(digits[c & 0xf]);
               }
               else
                  out.push_back(static_cast<char>(c));
         }
      }
      out += "\"}";
      return out;
   }

   std::int64_t NativeFunctions::getResult(std::uint32_t dest,
                                           std::int32_t  destSize,
                                           std::uint32_t offset)
   {
      HOST_ENTERS(getResult);
      // (the instance makes no host call while it makes room, so the
      // result is as it is until the bytes are written)
      return deliver(fromOffset(result_value, offset), result_value.size(), dest, destSize);
   }

   void NativeFunctions::writeConsole(std::uint32_t strPtr, std::uint32_t len)
   {
      HOST_ENTERS(writeConsole);
      const auto str = bytesAt(strPtr, len);
      chargeCopied(str.size());
      // Console output goes to the trace and nowhere else
      if (!transactionContext.tracing)
         return;
      // TODO: limit total console size across all executions within transaction
      if (currentActContext->actionTrace.innerTraces.empty() ||
          !std::holds_alternative<ConsoleTrace>(
              currentActContext->actionTrace.innerTraces.back().inner))
         currentActContext->actionTrace.innerTraces.push_back({ConsoleTrace{}});
      auto& console =
          std::get<ConsoleTrace>(currentActContext->actionTrace.innerTraces.back().inner).console;
      console.append(str.begin(), str.end());
   }

   void NativeFunctions::abortMessage(std::uint32_t strPtr, std::uint32_t len)
   {
      HOST_ENTERS(abortMessage);
      const auto str     = bytesAt(strPtr, len);
      auto&      tc      = transactionContext;
      // The service's bytes as they are: nothing is put before them
      // (doc/consensus/host-api.md, section 4). Who it was is in the
      // action's trace.
      auto message = lossyText(str);
      // For the call that reached this service (NativeFunctions::call): the
      // exception in flight is the service's own abort, which has no cause
      // of the node's
      tc.serviceAbort = true;
      tc.abortError.assign(str.begin(), str.end());
      if (!tc.firstAbort)
         tc.firstAbort = message;
      // A caller replacing the error of a service below it: a developer
      // (a trace is kept) still sees where it began.
      if (tc.aborting && tc.tracing)
         throw std::runtime_error(*tc.firstAbort);
      throw std::runtime_error(std::move(message));
   }

   int32_t NativeFunctions::clockTimeGet(std::uint32_t id, std::uint32_t timePtr)
   {
      HOST_ENTERS(clockTimeGet);
      const auto time = pointerAt(timePtr, sizeof(std::uint64_t));
      check(isSubjectiveContext(*this), Cause::refused,
            "clockGetTime cannot be called in a deterministic context");
      clearResult(*this);
      std::chrono::nanoseconds result;
      if (id == 0)
      {  // CLOCK_REALTIME
         result = std::chrono::system_clock::now().time_since_epoch();
      }
      else if (id == 1)
      {  // CLOCK_MONOTONIC
         result = std::chrono::steady_clock::now().time_since_epoch();
      }
      else if (id == 2 || id == 3)
      {  // CLOCK_PROCESS_CPUTIME_ID or CLOCK_THREAD_CPUTIME_ID
         result = transactionContext.getBillableTime();
      }
      else
      {
         return wasi_errno_inval;
      }
      const std::uint64_t count = result.count();
      std::memcpy(time.data(), &count, sizeof(count));
      return 0;
   }

   void NativeFunctions::getRandom(std::uint32_t destPtr, std::uint32_t len)
   {
      HOST_ENTERS(getRandom);
      const auto dest = bytesAt(destPtr, len);
      check(isSubjectiveContext(*this), Cause::refused,
            "getRandom cannot be called in a deterministic context");
      std::random_device rng;
      std::ranges::generate(dest, [&] { return rng(); });
   }

   void NativeFunctions::sha256(std::uint32_t dataPtr, std::uint32_t len, std::uint32_t outPtr)
   {
      HOST_ENTERS(sha256);
      const auto data = bytesAt(dataPtr, len);
      const auto out  = pointerAt(outPtr, sizeof(Checksum256));
      // sha256Byte for each byte of the input, in place of hostByte, and
      // nothing for the 32 bytes written
      if (dbMode.indexThread) [[unlikely]]
      {
         std::uint64_t gas;
         if (__builtin_mul_overflow(std::uint64_t{data.size()}, index_gas::sha256Byte, &gas))
            gas = std::numeric_limits<std::uint64_t>::max();
         chargeGas(gas);
      }
      // A counted run of verify code: a hashed byte in place of a copied
      // one, and nothing for the 32 bytes written
      else if (claimGas) [[unlikely]]
      {
         std::uint64_t gas;
         if (__builtin_mul_overflow(std::uint64_t{data.size()}, claim_draws::byteHashed, &gas))
            gas = std::numeric_limits<std::uint64_t>::max();
         claimCharge(gas);
      }
      // No check of the run's mode: the answer depends on the caller's
      // memory alone. The two ranges may overlap: the digest is complete
      // before it is written.
      const auto digest = psibase::sha256(data.data(), data.size());
      std::memcpy(out.data(), digest.data(), digest.size());
   }

   std::uint32_t NativeFunctions::indexEvent(std::uint64_t gas,
                                             std::uint32_t thread,
                                             std::uint64_t service,
                                             std::uint32_t keyPtr,
                                             std::uint32_t keyLen,
                                             std::uint32_t valuePtr,
                                             std::uint32_t valueLen,
                                             std::uint32_t flags)
   {
      HOST_ENTERS(indexEvent);
      // The key and the value are held to the caller's memory before the
      // numbers of the call are looked at: the value's too when the
      // request is a tombstone, whose value is not read
      // (index-refusal-vectors.txt, the `span` lines).
      const auto key        = bytesAt(keyPtr, keyLen);
      const auto valueBytes = bytesAt(valuePtr, valueLen);
      // As emitEvent: nothing a service can observe here differs between
      // nodes. The number returned is the request's place among the
      // block's index requests.
      transactionContext.failIfAborting();
      check(!dbMode.isSubjective && dbMode.isSync && !dbMode.indexThread, Cause::refused,
            "index requests can only be made by a transaction");
      if (auto refusal = indexRequestRefusal(thread, gas, keyLen, valueLen, flags))
         fail(Cause::argument, *refusal);
      std::optional<std::span<const char>> value;
      if (!(flags & indexTombstone))
         value = valueBytes;
      return transactionContext.blockContext.emitIndexEvent(code.codeNum, gas, thread,
                                                            AccountNumber{service}, key, value);
   }

   void NativeFunctions::indexSetRoot(std::uint32_t rootPtr, std::uint32_t rootLen)
   {
      HOST_ENTERS(indexSetRoot);
      const auto root  = bytesAt(rootPtr, rootLen);
      auto&      block = transactionContext.blockContext;
      check(dbMode.indexThread.has_value(), Cause::refused,
            "a root is reported on an index thread only");
      check(block.indexCannotFail, Cause::refused,
            "only an index service that cannot fail reports a root");
      check(rootLen == 32, Cause::argument, "a root is 32 bytes");
      Checksum256 value;
      std::memcpy(value.data(), root.data(), value.size());
      // One tree, one root: the chain's root service's. What another
      // service reports is not kept.
      if (block.indexRootService == code.codeNum)
         block.indexRoot = value;
   }

   std::uint64_t NativeFunctions::indexGasStated()
   {
      HOST_ENTERS(indexGasStated);
      // The same on every node: it is what the transaction's own
      // indexEvent calls said.
      check(!dbMode.isSubjective && dbMode.isSync && !dbMode.indexThread, Cause::refused,
            "the gas of index requests is a transaction's");
      check(code.flags & CodeRow::isPrivileged, Cause::refused,
            "indexGasStated requires privileges");
      return transactionContext.blockContext.indexGasStated;
   }

   std::uint64_t NativeFunctions::getSequence()
   {
      HOST_ENTERS(getSequence);
      // A service that was told of an abort gets no number, as it gets
      // nothing else.
      transactionContext.failIfAborting();
      // The same on every node that applies the block: counted only where
      // every node runs the same calls in the same order, which is a
      // transaction and an index request. A query, a subjective callback
      // and the checking of a proof run on some nodes, or apart from the
      // block, and are refused.
      check(!dbMode.isSubjective && dbMode.isSync, Cause::refused,
            "getSequence can only be called by a transaction");
      // An execution has a share of its block's numbers (sequenceShare).
      // Looked at before the block's count: the one that took its share
      // fails by its own doing, whatever the block has left.
      check(transactionContext.sequenceTaken < sequenceShare, Cause::refused,
            "getSequence: this transaction has no more sequence numbers");
      // The block context is the caller's own: the block's for a
      // transaction, the index thread's for an index request, so each
      // database root counts apart and neither moves the other's count.
      auto& block = transactionContext.blockContext;
      // No number is given twice: the count never wraps within a block.
      check(block.sequenceCount <= maxSequenceCount, Cause::refused,
            "getSequence: the block has no more sequence numbers");
      const std::uint64_t count = block.sequenceCount++;
      ++transactionContext.sequenceTaken;
      // The root: 0 for the main state, which is all a transaction writes;
      // for an index request the number of the events database its thread
      // writes.
      const std::uint64_t root = dbMode.indexThread ? *dbMode.indexThread : 0;
      // The high half is the block's time in whole seconds: the block being
      // produced or applied for a transaction, the block whose events are
      // being indexed for an index request (the thread's block context is
      // given that block's time). A block's time is a whole second later
      // than its parent's (BlockContext::start), so the count, which begins
      // again in every block, never meets the same high half twice.
      const auto seconds = std::chrono::duration_cast<Seconds>(
                               block.current.header.time.time_since_epoch())
                               .count();
      return (static_cast<std::uint64_t>(static_cast<std::uint32_t>(seconds)) << 32) |
             (root << 24) | count;
   }

   void NativeFunctions::setMaxCpuTime(uint64_t nanoseconds)
   {
      HOST_ENTERS(setMaxCpuTime);
      check(code.flags & CodeRow::isPrivileged, Cause::refused,
            "setMaxCpuTime requires privileges");
      clearResult(*this);
      // Ensure no overflow by capping the value. The exact value is not visible to
      // wasm and does not affect consensus and there's no way a transaction can
      // run for 300 years.
      if (transactionContext.blockContext.isProducing)
         transactionContext.setWatchdog(saturatingCast<RunClock::duration>(
             std::chrono::duration<std::uint64_t, std::nano>(nanoseconds)));
   }

   namespace
   {
      // A call of another service. Returns the size of the callee's return
      // value, or -size - 1 of the bytes of its abort; either is left as
      // the result.
      std::int32_t callService(NativeFunctions& self, const Action& act, std::uint64_t flagsRaw)
      {
         auto& tc = self.transactionContext;
         // (said before the node looks at the call: what ends the run
         // before this line leaves no run a token could stand for)
         if (self.dbMode.verifyOnly)
            tc.verifyMadeCall = true;
         auto& transactionStack = tc.remainingStack;
         auto  saved            = transactionStack;
         auto  restoreStack     = psibase::finally{[&] { transactionStack = saved; }};
         auto  remainingStack   = self.currentExecContext->remainingStack();
         check(remainingStack >= VMOptions::stack_usage_for_call, Cause::stack, "stack overflow");
         remainingStack -= VMOptions::stack_usage_for_call;
         tc.remainingStack = remainingStack;
         auto callOpen     = tc.enterCall();

         auto flags = static_cast<CallFlags>(flagsRaw);
         if (flags == CallFlags::runModeRpc || flags == CallFlags::runModeCallback)
         {
            check(self.dbMode.isSync && !self.dbMode.isSubjective && !self.dbMode.indexThread,
                  Cause::refused, "Can only change run mode in a transaction");
         }
         else if (flags == CallFlags::runModeVerify)
         {
            // A service has a claim checked (claims-build.md, 3.5): from a
            // transaction's run and from a node's own runs. Verify code of
            // either kind calls verify code with no flag.
            check(!self.dbMode.verifyOnly, Cause::refused,
                  "Can only change run mode in a transaction");
         }
         else if (flags != CallFlags::none)
         {
            fail(Cause::argument, "Invalid call flags: " + std::to_string(flagsRaw));
         }
         auto callerFlags = self.code.flags;
         if (act.sender != self.code.codeNum)
         {
            check((self.code.flags & CodeRow::isPrivileged) != 0, Cause::refused,
                  "service is not authorized to call as another sender");
            callerFlags |= ExecutionContext::callerSudo;
         }

         // Runs the call. True if the called service aborted: the caller
         // is then told, with what the service passed to abortMessage.
         auto run = [&](ActionTrace& trace)
         {
            // THE GAS GOES WITH THE CALL (doc/consensus/claims-build.md,
            // 4.4, "The order of calls"): a run that is counted has one
            // count, across every code it enters. What the caller has left
            // is what the callee is given, from the first operator it
            // runs, and what the callee leaves is the caller's again,
            // however the call ended (a callee that used it all leaves the
            // caller none).
            const bool counted = tc.fuel.has_value();
            if (counted && self.gasLeft)
               tc.fuel = self.gasLeft(self);
            auto handBack = psibase::finally{[&]
                                             {
                                                if (counted && tc.fuel && self.setGas)
                                                   self.setGas(self, *tc.fuel);
                                             }};
            try
            {
               tc.serviceAbort = false;
               tc.execCalledAction(callerFlags, act, trace, flags);
            }
            catch (const TimeoutException&)
            {
               throw;
            }
            catch (...)
            {
               // Only a service's own abort is given to its caller. A limit,
               // a trap or anything else the node decided ends the
               // transaction as it always did.
               if (!tc.serviceAbort || tc.blockContext.deferral)
                  throw;
               tc.serviceAbort = false;
               // The abort of code a service had asked (claims-build.md,
               // 3.5) is an answer: the caller is told and its run goes
               // on. The code wrote nothing and its instances are gone.
               // The abort of any other callee fails the transaction
               // whatever the caller does next.
               if (flags != CallFlags::runModeVerify)
                  tc.aborting = true;
               return true;
            }
            // A service that was told of an abort must itself abort. One
            // that returns instead ends the transaction here, with the
            // node's cause: no caller above it runs again.
            tc.failIfAborting();
            return false;
         };
         auto aborted = [&]
         {
            // -size(error) - 1: negative says this is the error and not the
            // result, and an empty error (-1) is not an empty result (0).
            // (the abort of code a service had asked is an answer: nothing
            // of it is kept for a later abort)
            if (flags == CallFlags::runModeVerify)
               setResult(self, std::exchange(tc.abortError, {}));
            else
               setResult(self, std::vector<char>(tc.abortError));
            return -static_cast<std::int32_t>(self.result_value.size()) - 1;
         };

         if (!tc.tracing)
         {
            // No trace: the call leaves nothing behind but its result, which
            // is handed on, not copied.
            ActionTrace untraced;
            if (run(untraced))
               return aborted();
            return static_cast<std::int32_t>(setResult(self, std::move(untraced.rawRetval)));
         }
         auto& innerTraces = self.currentActContext->actionTrace.innerTraces;
         innerTraces.push_back({ActionTrace{}});
         auto& inner_action_trace = std::get<ActionTrace>(innerTraces.back().inner);
         // TODO: avoid reserialization
         if (run(inner_action_trace))
            return aborted();
         return static_cast<std::int32_t>(setResult(self, inner_action_trace.rawRetval));
      }
   }  // namespace

   std::int64_t NativeFunctions::call(std::uint64_t sender,
                                      std::uint64_t service,
                                      std::uint64_t method,
                                      std::uint32_t argsPtr,
                                      std::uint32_t argsLen,
                                      std::uint64_t flagsRaw,
                                      std::uint32_t dest,
                                      std::int32_t  destSize)
   {
      HOST_ENTERS(call);
      const auto args = bytesAt(argsPtr, argsLen);
      chargeCopied(args.size());
      // The arguments are read out of the caller's memory before anything
      // runs: the callee may be this instance, and its destination may lie
      // over them.
      const Action act{AccountNumber{sender}, AccountNumber{service}, MethodNumber{method},
                       std::vector<char>(args.begin(), args.end())};
      // (No index service comes here: its `call` is refused where it
      // enters, whatever it names. It is alone with its database, which it
      // has from the two handles it starts with.)
      const std::int32_t size = callService(*this, act, flagsRaw);
      // What the call left as the result is the return value, or the bytes
      // of an abort when its size came back as -size - 1. It stays the
      // result for getResult (what did not fit).
      const auto answer = deliver(result_value, result_value.size(), dest, destSize);
      if (size >= 0)
         return answer;
      if (destSize > 0)
         return -answer - 1;
      // The alloc form: -size - 1 above the pointer
      return ((-(answer >> 32) - 1) << 32) | (answer & 0xffff'ffff);
   }

   void NativeFunctions::setRetval(std::uint32_t dataPtr, std::uint32_t len)
   {
      HOST_ENTERS(setRetval);
      const auto data = bytesAt(dataPtr, len);
      chargeCopied(data.size());
      currentActContext->actionTrace.rawRetval.assign(data.begin(), data.end());
      clearResult(*this);
   }

   uint32_t NativeFunctions::kvOpen(std::uint32_t dbRaw,
                                    std::uint32_t prefixPtr,
                                    std::uint32_t prefixLen,
                                    std::uint32_t mode)
   {
      HOST_ENTERS(kvOpen);
      const auto prefix = bytesAt(prefixPtr, prefixLen);
      chargeBytes(prefix.size());
      check(prefix.size() <= transactionContext.config.maxKeySize, Cause::argument,
            "key is too big");

      auto db = static_cast<DbId>(dbRaw);

      bool isRead  = false;
      bool isWrite = false;
      switch (mode)
      {
         case uint32_t(KvMode::read):
            isRead = true;
            break;
         case uint32_t(KvMode::write):
            isWrite = true;
            break;
         case uint32_t(KvMode::readWrite):
            isRead  = true;
            isWrite = true;
            break;
         default:
            // (a number that is no mode is the argument's content)
            fail(Cause::argument, "invalid mode");
      }

      if (!(code.flags & CodeRow::isPrivileged))
      {
         fail(Cause::refused, "service may not open databases");
      }

      // The run mode's rule, the same one every use of the handle is held
      // to (gofractally/psibase#2416)
      checkDbAccess(dbMode, db, isRead, isWrite);
      if (db == DbId::nativeSubjective || db == DbId::nativeSession || db == DbId::subjective ||
          db == DbId::session || db == DbId::temporary)
      {
         check(code.flags & ExecutionContext::isLocal, Cause::refused,
               "service may not open this db");
      }

      return static_cast<std::uint32_t>(
          buckets.open(db, std::vector(prefix.begin(), prefix.end()), static_cast<KvMode>(mode),
                       transactionContext.getWasmConfig().maxHandles));
   }

   uint32_t NativeFunctions::kvOpenAt(std::uint32_t handle,
                                      std::uint32_t prefixPtr,
                                      std::uint32_t prefixLen,
                                      std::uint32_t mode)
   {
      HOST_ENTERS(kvOpenAt);
      const auto  prefix    = bytesAt(prefixPtr, prefixLen);
      const auto& bucket    = buckets[static_cast<KvHandle>(handle)];
      auto        newPrefix = bucket.key(prefix);
      check(newPrefix.size() <= transactionContext.config.maxKeySize, Cause::argument,
            "key is too big");
      check((static_cast<std::uint32_t>(bucket.mode) & mode) == mode, Cause::refused,
            "Cannot increase permissions");

      return static_cast<std::uint32_t>(
          buckets.open(bucket.db, newPrefix, static_cast<KvMode>(mode),
                       transactionContext.getWasmConfig().maxHandles));
   }

   void NativeFunctions::kvClose(uint32_t handle)
   {
      HOST_ENTERS(kvClose);
      buckets.close(static_cast<KvHandle>(handle));
   }

   void NativeFunctions::exportHandles(std::uint32_t dataPtr, std::uint32_t len)
   {
      HOST_ENTERS(exportHandles);
      const std::span<const char> data = bytesAt(dataPtr, len);
      // (an index service is refused this call before it is looked at)
      chargeCopied(data.size());
      using Handles = std::vector<KvHandle>;
      check(psio::validate_strict<Handles>(psio::pssz{}, data).ok(), Cause::argument,
            "Expected list of handles");
      auto handles = psio::pssz_view<Handles>{data};
      check(handles.size() <= transactionContext.getWasmConfig().maxHandles, Cause::limit,
            "Too many handles exported");
      transactionContext.exportedHandles.clear();
      transactionContext.exportedHandles.reserve(handles.size());
      for (auto handle : handles)
      {
         transactionContext.exportedHandles.push_back(buckets[handle]);
      }
   }

   std::int64_t NativeFunctions::importHandles(std::uint32_t dest, std::int32_t destSize)
   {
      HOST_ENTERS(importHandles);
      // The list is the result too: what did not fit is getResult's
      setResult(*this,
                psio::to_pssz(buckets.add(std::move(transactionContext.importedHandles),
                                          transactionContext.getWasmConfig().maxHandles)));
      return deliver(result_value, result_value.size(), dest, destSize);
   }

   namespace
   {
      // Whether the key is of a row of stored code: table 3 of `native`
      bool isStoredCode(DbId db, std::span<const char> fullKey)
      {
         return db == DbId::native && fullKey.size() >= sizeof(NativeTableNum) &&
                nativeTableOf(fullKey) == codeByHashTable;
      }
   }  // namespace

   std::uint64_t storedRowCost(DbId db, std::span<const char> fullKey, std::span<const char> value)
   {
      std::uint64_t valueLen = value.size();
      if (isStoredCode(db, fullKey) &&
          psio::validate_strict<CodeByHashRow>(psio::pssz{}, value).ok())
      {
         auto code = psio::pssz_view<CodeByHashRow>(value);
         valueLen  = std::max(valueLen, 4 * std::uint64_t{code.inflatedSize()});
      }
      return storageCost(fullKey.size(), valueLen);
   }

   CountedChange countedChange(DbId                                    db,
                               std::span<const char>                   fullKey,
                               const std::optional<std::span<const char>>& before,
                               const std::optional<std::span<const char>>& after)
   {
      const auto cost = [&](const std::optional<std::span<const char>>& value)
      { return value ? storedRowCost(db, fullKey, *value) : std::uint64_t{0}; };
      const auto old = cost(before);
      const auto now = cost(after);
      if (now >= old)
         return {now - old, 0};
      if (isStoredCode(db, fullKey))
         return {0, 0};
      return {0, old - now};
   }

   namespace
   {
      // kvPut once its answer is known. `write` false: every check of the
      // arguments is made and nothing is written or counted (a put whose
      // condition does not hold).
      void putRow(NativeFunctions&      self,
                  std::uint32_t         handle,
                  std::span<const char> key,
                  std::span<const char> value,
                  bool                  write)
      {
         auto& transactionContext = self.transactionContext;
         auto& database           = self.database;
         // Nothing a caller does after an abort can last
         transactionContext.failIfAborting();
         const auto& bucket = self.buckets[static_cast<KvHandle>(handle)];
         if (!bucket.isWrite())
            fail(Cause::refused, "Cannot write to this db handle " + bucket.to_string());
         checkHandleWrite(self, bucket);
         auto fullKey  = bucket.key(key);
         auto bucketDb = bucket.db;
         check(fullKey.size() <= transactionContext.config.maxKeySize, Cause::argument,
               "key is too big");
         check(value.size() <= transactionContext.config.maxValueSize, Cause::argument,
               "value is too big");
         checkNotFailedEventsTable(bucketDb, fullKey);
         auto w = getDbWrite(self, bucketDb, fullKey);
         if (w.chargeable && !write)
         {
            // The rows of native are held to their rules either way
            if (w.refundable && bucketDb == DbId::native)
               verifyWriteConstrained(transactionContext, fullKey, {value.data(), value.size()},
                                      database.kvGetRaw(bucketDb, fullKey));
         }
         else if (w.chargeable)
         {
            // What the row is billed as is counted here and nowhere
            // else (doc/consensus/storage-billing.md): a fixed
            // function of the two sizes, the same on every chain.
            // Nothing is read from the chain's configuration for it.
            auto& usage = transactionContext.storageUsage;
            if (w.refundable)
            {
               auto existing = database.kvGetRaw(bucketDb, fullKey);
               // nativeConstrained is both refundable and chargeable: its
               // rows are held to their rules before they are counted (a
               // row of stored code is counted by what it states).
               //
               // The row that is replaced lies in the database's one
               // buffer, and the checks read other rows through it
               // (admission reads the chain's status row): the checks
               // and the count are given bytes of their own.
               std::vector<char> held;
               if (bucketDb == DbId::native)
               {
                  if (existing)
                  {
                     held.assign(existing->begin(), existing->end());
                     existing = std::span<const char>{held};
                  }
                  verifyWriteConstrained(transactionContext, fullKey,
                                         {value.data(), value.size()}, existing);
                  admitStoredCode(transactionContext, fullKey, {value.data(), value.size()},
                                  false);
               }
               const auto change =
                   countedChange(bucketDb, fullKey, existing,
                                 std::span<const char>{value.data(), value.size()});
               usage.objectiveAdded += change.added;
               usage.objectiveRemoved += change.removed;
            }
            else
            {
               // The write-only database: the row a put replaces is
               // never read, so every put is a new row.
               usage.writeOnlyAdded += storageCost(fullKey.size(), value.size());
            }
         }
         else if (bucketDb == DbId::nativeSubjective)
         {
            verifyWriteSubjective(database, self.code.codeNum,
                                  (self.code.flags & ExecutionContext::isLocal) != 0, fullKey,
                                  {value.data(), value.size()});
            if (write)
            {
               admitStoredCode(transactionContext, fullKey, {value.data(), value.size()}, true);
               noteRunPosted(transactionContext, fullKey);
            }
         }
         else if (write && bucketDb == DbId::nativeSession)
         {
            if (!verifyWriteSession(self, fullKey, {value.data(), value.size()}))
               return;
         }
         if (write)
         {
            database.kvPutRaw(bucketDb, {fullKey.data(), fullKey.size()},
                              {value.data(), value.size()});
            if (bucketDb == DbId::native)
               checkClaimedCodeStays(transactionContext, fullKey);
         }
      }

      // kvRemove of a key of the handle, given whole (with the handle's
      // prefix): what kvRemoveRange is defined as, row by row.
      void removeKey(NativeFunctions& self, std::uint32_t handle, std::span<const char> fullKey)
      {
         auto& transactionContext = self.transactionContext;
         auto& database           = self.database;
         transactionContext.failIfAborting();
         const auto& bucket = self.buckets[static_cast<KvHandle>(handle)];
         if (!bucket.isWrite())
            fail(Cause::refused, "Cannot write to this db handle " + bucket.to_string());
         checkHandleWrite(self, bucket);
         auto bucketDb = bucket.db;
         checkNotFailedEventsTable(bucketDb, fullKey);
         auto w = getDbWrite(self, bucketDb, fullKey);
         if (w.refundable)
         {
            if (auto existing = database.kvGetRaw(bucketDb, fullKey))
            {
               // (refused before it is counted)
               if (bucketDb == DbId::native)
               {
                  verifyRemoveConstrained(transactionContext, fullKey, *existing);
               }
               // (a row of stored code is never counted as removed)
               transactionContext.storageUsage.objectiveRemoved +=
                   countedChange(bucketDb, fullKey, existing, std::nullopt).removed;
            }
         }
         if (bucketDb == DbId::nativeSubjective)
         {
            verifyRemoveSubjective(self.code.codeNum,
                                   (self.code.flags & ExecutionContext::isLocal) != 0, fullKey);
            noteRunRemoved(transactionContext, fullKey);
         }
         database.kvRemoveRaw(bucketDb, fullKey);
         if (bucketDb == DbId::native)
            checkClaimedCodeStays(transactionContext, fullKey);
      }
   }  // namespace

   std::int64_t NativeFunctions::kvPut(std::uint32_t handle,
                                       std::uint32_t keyPtr,
                                       std::uint32_t keyLen,
                                       std::uint32_t valuePtr,
                                       std::uint32_t valueLen,
                                       std::uint32_t flags)
   {
      HOST_ENTERS(kvPut);
      const auto key   = bytesAt(keyPtr, keyLen);
      const auto value = bytesAt(valuePtr, valueLen);
      check(flags <= 2, Cause::argument, "kvPut: unknown flags");
      chargeBytes(std::uint64_t{key.size()} + value.size());
      return timeDb(
          *this,
          [&]() -> std::int64_t
          {
             // What was there, where the service may know: through a handle
             // it can read, of a database that reads the same on every
             // node.
             std::optional<std::int64_t> was;
             {
                const auto& bucket = buckets[static_cast<KvHandle>(handle)];
                if (bucket.isRead() && dbAccessRefusal(dbMode, bucket.db, true, false) == nullptr)
                {
                   auto fullKey  = bucket.key(key);
                   auto existing = database.kvGetRaw(bucket.db, fullKey);
                   if (existing && erasedFailedEvent(*this, bucket.db, fullKey, *existing))
                      existing.reset();
                   was = existing ? static_cast<std::int64_t>(existing->size()) : -1;
                }
             }
             if (!was)
             {
                check(flags == 0, Cause::refused,
                      "kvPut: a database that is not read takes no condition");
                putRow(*this, handle, key, value, true);
                return -2;
             }
             const bool write = flags == 1 ? *was < 0 : flags == 2 ? *was >= 0 : true;
             // Every check is made whether or not the row is written
             putRow(*this, handle, key, value, write);
             return *was;
          });
   }

   void NativeFunctions::kvRemove(std::uint32_t handle, std::uint32_t keyPtr, std::uint32_t keyLen)
   {
      HOST_ENTERS(kvRemove);
      const auto key = bytesAt(keyPtr, keyLen);
      chargeBytes(key.size());
      timeDbVoid(*this,
                 [&]
                 {
                    auto fullKey = buckets[static_cast<KvHandle>(handle)].key(key);
                    removeKey(*this, handle, fullKey);
                 });
   }

   namespace
   {
      // The most rows one kvScan returns and one kvRemoveRange removes, and
      // the bytes of a ScanResult with no rows (`numbers` of
      // doc/consensus/host-api.json: MAX_SCAN_ROWS, MAX_REMOVE_ROWS,
      // SCAN_RESULT_FIXED).
      inline constexpr std::uint32_t maxScanRows     = 64;
      inline constexpr std::uint32_t maxRemoveRows   = 1024;
      inline constexpr std::size_t   scanResultFixed = 17;

      // `more` of kvScan and kvRemoveRange when the ROW LIMIT stops the walk
      // (doc/consensus/host-api.md, section 2; the owner's ruling, mail
      // 0320): true whenever maxRows stopped it, WITHOUT LOOKING FURTHER. A
      // range of exactly maxRows rows answers more = true, and the next
      // call returns no row. Called after the walk took a row; true: the
      // walk stops here.
      inline bool stoppedByRows(std::size_t rows, std::size_t maxRows, bool& more)
      {
         if (rows < maxRows)
            return false;
         more = true;
         return true;
      }

      // The first key after every key that starts with `prefix`: the end
      // of the range of those keys. Empty, which is no bound, when there
      // is no such key.
      std::vector<char> prefixEnd(std::span<const char> prefix)
      {
         auto size = prefix.size();
         while (size > 0 && static_cast<unsigned char>(prefix[size - 1]) == 0xff)
            --size;
         std::vector<char> result(prefix.begin(), prefix.begin() + size);
         if (size)
            ++result[size - 1];
         return result;
      }

      // The range of a scan or of a range removal, as keys of the database:
      // [low, high), an empty `high` being no bound, walked from the bottom
      // or from the top.
      struct ScanRange
      {
         std::vector<char> low;
         std::vector<char> high;
         bool              reverse;
      };

      // kvScan's and kvRemoveRange's range, from their arguments
      // (doc/consensus/host-api.md, section 2): relative to the handle's
      // prefix; an empty `upper` is the end of the handle's own keys; a
      // flag that excludes `lower` or includes `upper` is one zero byte on
      // the node's own copy of the bound. The handle must be one the
      // service reads.
      ScanRange scanRange(NativeFunctions&      self,
                          const Bucket&         bucket,
                          std::span<const char> lower,
                          std::span<const char> upper,
                          std::uint32_t         flags)
      {
         constexpr std::uint32_t reverse       = 1;
         constexpr std::uint32_t lowerExcluded = 2;
         constexpr std::uint32_t upperIncluded = 4;
         if (!bucket.isRead())
            fail(Cause::refused, "Cannot read from this db handle " + bucket.to_string());
         checkHandleRead(self, bucket);
         check(bucket.prefix.size() + std::max(lower.size(), upper.size()) <=
                   self.transactionContext.config.maxKeySize,
               Cause::argument, "key is too big");
         ScanRange range{bucket.key(lower), {}, (flags & reverse) != 0};
         if (flags & lowerExcluded)
            range.low.push_back(0);
         if (upper.empty())
            range.high = prefixEnd(bucket.prefix);
         else
         {
            range.high = bucket.key(upper);
            if (flags & upperIncluded)
               range.high.push_back(0);
         }
         return range;
      }

      // Gives `row` each row of the range in the range's order, until it
      // says to stop. Every step is one bounded search of the store: its
      // bound is the longest prefix the two ends share, which holds the
      // whole range. What `row` is given is the store's: good until the
      // next search.
      template <typename F>
      void walk(NativeFunctions& self, DbId db, ScanRange range, F&& row)
      {
         auto& database = self.database;
         for (;;)
         {
            const bool bounded = !range.high.empty();
            if (bounded && !std::ranges::lexicographical_compare(
                               range.low, range.high, std::less<>{},
                               [](char c) { return static_cast<unsigned char>(c); },
                               [](char c) { return static_cast<unsigned char>(c); }))
               return;
            // A run that is out of time ends here as it would in wasm
            if (self.transactionContext.timedOut())
               throw TimeoutException{};
            std::size_t shared = 0;
            if (bounded)
               shared = std::ranges::mismatch(range.low, range.high).in1 - range.low.begin();
            std::optional<Database::KVResult> found;
            if (!range.reverse)
               found = greaterEqualNotErased(self, db, range.low, shared);
            else
               found = belowErased(self, db,
                                   bounded ? database.kvLessThanRaw(db, range.high, shared)
                                           : database.kvMaxRaw(db, {}),
                                   shared);
            if (!found)
               return;
            const auto less = [](std::span<const char> a, std::span<const char> b)
            {
               return std::ranges::lexicographical_compare(
                   a, b, std::less<>{}, [](char c) { return static_cast<unsigned char>(c); },
                   [](char c) { return static_cast<unsigned char>(c); });
            };
            if (!range.reverse)
            {
               if (bounded && !less(found->key, range.high))
                  return;
               range.low.assign(found->key.begin(), found->key.end());
               range.low.push_back(0);
            }
            else
            {
               if (less(found->key, range.low))
                  return;
               if (found->key.empty())
               {
                  // Nothing is below the empty key
                  row(*found);
                  return;
               }
               range.high.assign(found->key.begin(), found->key.end());
            }
            if (!row(*found))
               return;
         }
      }

      void put32(std::vector<char>& out, std::uint32_t value)
      {
         for (int i = 0; i < 4; ++i)
            out.push_back(static_cast<char>(value >> (8 * i)));
      }
      void set32(std::vector<char>& out, std::size_t at, std::uint32_t value)
      {
         for (int i = 0; i < 4; ++i)
            out[at + i] = static_cast<char>(value >> (8 * i));
      }
   }  // namespace

   std::int64_t NativeFunctions::kvRemoveRange(std::uint32_t handle,
                                               std::uint32_t lowerPtr,
                                               std::uint32_t lowerLen,
                                               std::uint32_t upperPtr,
                                               std::uint32_t upperLen,
                                               std::uint32_t flags,
                                               std::uint32_t maxRowsAsked)
   {
      HOST_ENTERS(kvRemoveRange);
      const auto lower = bytesAt(lowerPtr, lowerLen);
      const auto upper = bytesAt(upperPtr, upperLen);
      check(maxRowsAsked != 0, Cause::argument, "kvRemoveRange: maxRows is 0");
      const std::size_t maxRows = std::min(maxRowsAsked, maxRemoveRows);
      chargeBytes(std::uint64_t{lower.size()} + upper.size());
      check((flags & ~std::uint32_t{7}) == 0, Cause::argument, "unknown flags of a range");
      return timeDb(
          *this,
          [&]() -> std::int64_t
          {
             // (a copy: removing a row does not change the handles, but the
             // reference is not kept across the calls that could)
             const Bucket bucket = buckets[static_cast<KvHandle>(handle)];
             auto         range  = scanRange(*this, bucket, lower, upper, flags);
             // The rows a scan of the range returns, in its order: the keys
             // first, then each removed as kvRemove removes it.
             std::vector<std::vector<char>> keys;
             bool                           more = false;
             walk(*this, bucket.db, std::move(range),
                  [&](const Database::KVResult& row)
                  {
                     keys.emplace_back(row.key.begin(), row.key.end());
                     return !stoppedByRows(keys.size(), maxRows, more);
                  });
             for (const auto& key : keys)
             {
                if (dbMode.indexThread) [[unlikely]]
                   chargeGas(index_gas::removeRow);
                chargeBytes(key.size() - bucket.prefix.size());
                removeKey(*this, handle, key);
             }
             return (std::int64_t{more} << 32) | static_cast<std::int64_t>(keys.size());
          });
   }

   std::int64_t NativeFunctions::kvGet(std::uint32_t handle,
                                       std::uint32_t keyPtr,
                                       std::uint32_t keyLen,
                                       std::uint32_t dest,
                                       std::int32_t  destSize,
                                       std::uint32_t offset)
   {
      HOST_ENTERS(kvGet);
      const auto key = bytesAt(keyPtr, keyLen);
      chargeBytes(key.size());
      // The value is the node's own copy before anything is written: the
      // destination may lie over the key, and psibase_alloc runs wasm.
      // Neither the result nor anything else of a read outlives the call.
      std::optional<std::vector<char>> value = timeDb(
          *this,
          [&]() -> std::optional<std::vector<char>>
          {
             const auto& bucket = buckets[static_cast<KvHandle>(handle)];
             if (!bucket.isRead())
                fail(Cause::refused, "Cannot read from this db handle " + bucket.to_string());
             checkHandleRead(*this, bucket);
             auto fullKey = bucket.key(key);
             check(fullKey.size() <= transactionContext.config.maxKeySize, Cause::argument,
                   "key is too big");
             auto result = database.kvGetRaw(bucket.db, fullKey);
             if (!result || erasedFailedEvent(*this, bucket.db, fullKey, *result))
                return std::nullopt;
             return std::vector<char>(result->begin(), result->end());
          });
      if (!value)
         return -1;
      return deliver(fromOffset(*value, offset), value->size(), dest, destSize);
   }

   std::int64_t NativeFunctions::kvScan(std::uint32_t handle,
                                        std::uint32_t lowerPtr,
                                        std::uint32_t lowerLen,
                                        std::uint32_t upperPtr,
                                        std::uint32_t upperLen,
                                        std::uint32_t flags,
                                        std::uint32_t dest,
                                        std::int32_t  destSize,
                                        std::uint32_t maxRowsAsked,
                                        std::uint32_t maxValue)
   {
      HOST_ENTERS(kvScan);
      const auto lower = bytesAt(lowerPtr, lowerLen);
      const auto upper = bytesAt(upperPtr, upperLen);
      check(maxRowsAsked != 0, Cause::argument, "kvScan: maxRows is 0");
      const std::size_t maxRows = std::min(maxRowsAsked, maxScanRows);
      // The room: destSize when positive, -destSize when negative, no limit
      // when 0
      const std::optional<std::size_t> room =
          destSize == 0 ? std::nullopt
                        : std::optional<std::size_t>{
                              static_cast<std::size_t>(destSize < 0 ? -std::int64_t{destSize}
                                                                    : std::int64_t{destSize})};
      check(!room || *room >= scanResultFixed, Cause::argument,
            "kvScan: the destination holds no result");
      chargeBytes(std::uint64_t{lower.size()} + upper.size());
      check((flags & ~std::uint32_t{7}) == 0, Cause::argument, "unknown flags of a range");
      // Whole rows, each the node's own copy: nothing of the read outlives
      // the call, and nothing is written before the walk is over.
      struct Row
      {
         std::vector<char> key;        // without the handle's prefix
         std::vector<char> value;      // its first min(size, maxValue) bytes
         std::uint32_t     valueSize;  // the true size
      };
      std::vector<Row> rows;
      bool             more = false;
      std::uint32_t    need = 0;
      std::size_t      size = scanResultFixed;
      timeDbVoid(*this,
                 [&]
                 {
                    const auto& bucket = buckets[static_cast<KvHandle>(handle)];
                    const auto  prefix = bucket.prefix.size();
                    auto        range  = scanRange(*this, bucket, lower, upper, flags);
                    walk(*this, bucket.db, std::move(range),
                         [&](const Database::KVResult& row)
                         {
                            const auto key    = row.key.subspan(prefix);
                            const auto copied = std::min<std::size_t>(row.value.size(), maxValue);
                            const auto with =
                                size + 4 + 2 + key.size() + (maxValue != 0 ? 4 + copied : 0);
                            if (room && with > *room)
                            {
                               // Whole rows as asked: this one is not
                               // returned in part
                               more = true;
                               need = static_cast<std::uint32_t>(with);
                               return false;
                            }
                            size = with;
                            rows.push_back({{key.begin(), key.end()},
                                            {row.value.begin(), row.value.begin() + copied},
                                            static_cast<std::uint32_t>(row.value.size())});
                            return !stoppedByRows(rows.size(), maxRows, more);
                         });
                 });
      if (dbMode.indexThread) [[unlikely]]
      {
         std::uint64_t gas;
         if (__builtin_mul_overflow(std::uint64_t{rows.size()}, index_gas::scanRow, &gas))
            gas = std::numeric_limits<std::uint64_t>::max();
         chargeGas(gas);
      }
      // The packed ScanResult (doc/consensus/host-api-vectors/scan-result.json):
      // more, need, the offsets of the three lists, then the true sizes,
      // the keys and (when values are asked for) the values.
      std::vector<char> packed;
      packed.reserve(size);
      // assign, not push_back: GCC 15 warns there (-Wfree-nonheap-object)
      packed.assign(1, more ? 1 : 0);
      put32(packed, need);
      put32(packed, scanResultFixed);
      put32(packed, 0);
      put32(packed, 0);
      for (const auto& row : rows)
         put32(packed, row.valueSize);
      set32(packed, 9, static_cast<std::uint32_t>(packed.size()));
      std::uint32_t at = 2 * static_cast<std::uint32_t>(rows.size());
      for (const auto& row : rows)
      {
         packed.push_back(static_cast<char>(at));
         packed.push_back(static_cast<char>(at >> 8));
         at += static_cast<std::uint32_t>(row.key.size());
      }
      for (const auto& row : rows)
         packed.insert(packed.end(), row.key.begin(), row.key.end());
      set32(packed, 13, static_cast<std::uint32_t>(packed.size()));
      if (maxValue != 0)
      {
         at = 4 * static_cast<std::uint32_t>(rows.size());
         for (const auto& row : rows)
         {
            put32(packed, at);
            at += static_cast<std::uint32_t>(row.value.size());
         }
         for (const auto& row : rows)
            packed.insert(packed.end(), row.value.begin(), row.value.end());
      }
      check(packed.size() == size, Cause::node,
            "kvScan: the size of the result is not what was counted");
      return deliver(packed, packed.size(), dest, destSize);
   }

   // What this execution has stored and freed so far
   // (doc/consensus/storage-billing.md)
   std::int64_t NativeFunctions::kvGetStorageUsage(std::uint32_t dest, std::int32_t destSize)
   {
      HOST_ENTERS(kvGetStorageUsage);
      const auto packed = storageUsage();
      return deliver(packed, packed.size(), dest, destSize);
   }

   std::vector<char> NativeFunctions::storageUsage()
   {
      check(code.flags & CodeRow::isPrivileged, Cause::refused,
            "kvGetStorageUsage requires privileges");
      return psio::to_pssz(transactionContext.storageUsage);
   }

   // The accounts this execution has called so far in its own run mode
   // (doc/consensus/service-count.md, "What a privileged service is told")
   std::int64_t NativeFunctions::getCalledServices(std::uint32_t dest, std::int32_t destSize)
   {
      HOST_ENTERS(getCalledServices);
      check(code.flags & CodeRow::isPrivileged, Cause::refused,
            "getCalledServices requires privileges");
      const auto names = transactionContext.calledServices();
      return deliver(names, names.size(), dest, destSize);
   }

   namespace
   {
      // VERIFY CODE, OF EITHER KIND, OPENS, COMMITS AND ABORTS NO SECTION OF
      // THE NODE'S OWN DATA (doc/consensus/claims-build.md, 3.2: the table
      // of what the run of a claim is refused, and "A producer's claim").
      // What such code decides hangs on its arguments and on the code it
      // calls. It could open no database of a section in any case; but
      // the calls themselves touch the state of the node's own data, and
      // where the context writes, the first of them takes the one lock of
      // that data until the action ends. So the three are refused
      // outright, by the mode alone: the code a claim names by its hash
      // and a listed verify service alike. The Rust node's
      // no_sections_in_verify, its words and its cause.
      void noSectionsInVerify(const DbMode& mode)
      {
         check(!mode.verifyOnly, Cause::refused,
               "subjective sections are disabled during proof verification");
      }
   }  // namespace

   void NativeFunctions::checkoutSubjective()
   {
      HOST_ENTERS(checkoutSubjective);
      noSectionsInVerify(dbMode);
      database.checkoutSubjective();
   }
   bool NativeFunctions::commitSubjective()
   {
      HOST_ENTERS(commitSubjective);
      noSectionsInVerify(dbMode);
      return database.commitSubjective(*transactionContext.blockContext.systemContext.sockets,
                                       transactionContext.ownedSockets);
   }
   void NativeFunctions::abortSubjective()
   {
      HOST_ENTERS(abortSubjective);
      noSectionsInVerify(dbMode);
      database.abortSubjective();
   }

   int32_t NativeFunctions::socketOpen(std::uint32_t argsPtr, std::uint32_t len)
   {
      HOST_ENTERS(socketOpen);
      const std::span<const char> args = bytesAt(argsPtr, len);
      check(isSubjectiveContext(*this), Cause::refused,
            "Sockets are only available during subjective execution");
      check(code.flags & CodeRow::isPrivileged, Cause::refused,
            "Service is not allowed to open sockets");
      check(code.flags & ExecutionContext::isLocal, Cause::refused,
            "Service is not allowed to open sockets");

      using Args = std::tuple<HttpRequest, std::optional<TLSInfo>, std::optional<SocketEndpoint>>;
      check(psio::validate_pssz<Args>(args).ok(), Cause::argument,
            "Malformed arguments to socketOpen");

      if (auto* callbacks =
              transactionContext.blockContext.systemContext.sharedDatabase.getCallbacks())
      {
         if (callbacks->socketOpen)
         {
            std::int32_t result = -1;
            callbacks->socketOpen(args,
                                  [&](const std::shared_ptr<Socket>& socket)
                                  {
                                     check(result == -1, Cause::node, "socket already added");
                                     transactionContext.blockContext.systemContext.sockets->add(
                                         *transactionContext.blockContext.writer, socket,
                                         &transactionContext.ownedSockets);
                                     result = socket->id;
                                  });
            check(result != -1, Cause::node, "socketOpen failed to add a socket");
            return result;
         }
      }
      return -static_cast<std::int32_t>(wasi_errno_nosys);
   }

   int32_t NativeFunctions::socketSend(int32_t       fd,
                                       std::uint32_t msgPtr,
                                       std::uint32_t len,
                                       std::uint32_t flags)
   {
      HOST_ENTERS(socketSend);
      const std::span<const char> msg = bytesAt(msgPtr, len);
      check(isSubjectiveContext(*this), Cause::refused,
            "Sockets are only available during subjective execution");
      check(code.flags & CodeRow::isPrivileged, Cause::refused,
            "Service is not allowed to write to socket");
      check(code.flags & ExecutionContext::isLocal, Cause::refused,
            "Service is not allowed to write to socket");
      check(dbMode.sockets, Cause::refused, "Sockets disabled during speculative execution");
      // The payload of a WebSocket's close frame (psibase/WebSocket.hpp,
      // WebSocketFlags::close): its form is checked here, at the call,
      // before the socket is looked at, before a send is held for its
      // block (Sockets::holdForBlock) and before anything is queued. The
      // caller is told whatever the socket is: a refusal that came only
      // when a held send is let go reaches no service.
      if (flags == WebSocketFlags::close)
         if (const auto words = closePayloadRefusal(msg); !words.empty())
            fail(Cause::argument, words);
      // The reply to an HTTP request says which block it was read at: the
      // head of this run, which is not the run that accepted the request
      // if the reply was deferred (gofractally/psibase#2357).
      HeadBlock head = [bc = &transactionContext.blockContext] { return bc->headStamp(); };
      return transactionContext.blockContext.systemContext.sockets->send(
          *transactionContext.blockContext.writer, fd, msg, flags, &head);
   }

   int32_t NativeFunctions::socketSetFlags(int32_t fd, std::uint32_t mask, std::uint32_t value)
   {
      HOST_ENTERS(socketSetFlags);
      check(isSubjectiveContext(*this), Cause::refused,
            "Sockets are only available during subjective execution");
      check(code.flags & CodeRow::isPrivileged, Cause::refused,
            "Service is not allowed to write to socket");
      check(code.flags & ExecutionContext::isLocal, Cause::refused,
            "Service is not allowed to write to socket");
      check(dbMode.sockets, Cause::refused, "Sockets disabled during speculative execution");
      return database.socketSetFlags(fd, mask, value,
                                     *transactionContext.blockContext.systemContext.sockets,
                                     transactionContext.ownedSockets);
   }

   void NativeFunctions::emitEvent(std::uint32_t kind, std::uint32_t eventPtr, std::uint32_t len)
   {
      HOST_ENTERS(emitEvent);
      const std::span<const char> event = bytesAt(eventPtr, len);
      // Everything a service can observe here is the same on every node:
      // the event is not looked at, and whether it is kept is not visible.
      //
      // A service that was told of an abort may still emit events for the
      // user interface, which go to the pusher with the failed run's; no
      // other kind.
      if (kind != static_cast<std::uint32_t>(EventKind::ui))
         transactionContext.failIfAborting();
      check(kind < numEventKinds, Cause::argument, "unknown kind of event");
      check(!dbMode.isSubjective && dbMode.isSync && !dbMode.indexThread, Cause::refused,
            "events can only be emitted by a transaction");
      // By size alone: no well-formed event is larger
      check(event.size() <= maxUiEventSize, Cause::argument, "event too large");
      transactionContext.blockContext.emitEvent(code.codeNum, static_cast<EventKind>(kind), event,
                                                transactionContext.eventStart);
   }

   namespace
   {
      EventIndexer& indexerOf(NativeFunctions& self)
      {
         check(self.code.flags & CodeRow::isPrivileged, Cause::refused,
               "Service is not allowed to index events");
         check(self.code.flags & ExecutionContext::isLocal, Cause::refused,
               "Service is not allowed to index events");
         auto port = self.transactionContext.blockContext.systemContext.indexerPort;
         check(port != nullptr, Cause::refused, "Events are indexed on the indexer's thread only");
         return *port;
      }
   }  // namespace

   uint32_t NativeFunctions::eventsRegion(std::uint32_t regionPtr, std::uint32_t len)
   {
      HOST_ENTERS(eventsRegion);
      const auto region = bytesAt(regionPtr, len);
      indexerOf(*this).registerRegion(region.data(), static_cast<std::uint32_t>(region.size()));
      return 0;
   }

   uint32_t NativeFunctions::eventsWait(std::uint32_t regionPtr,
                                        std::uint32_t len,
                                        std::uint32_t consumed)
   {
      HOST_ENTERS(eventsWait);
      const auto region = bytesAt(regionPtr, len);
      auto       result = indexerOf(*this).waitEvents(region.data(), consumed);
      if (result == EventIndexer::finished)
         transactionContext.blockContext.indexerFinished = true;
      return static_cast<std::uint32_t>(result);
   }

   int32_t NativeFunctions::socketSubscribe(int32_t       fd,
                                            std::uint32_t subscriptionPtr,
                                            std::uint32_t len)
   {
      HOST_ENTERS(socketSubscribe);
      const std::span<const char> subscription = bytesAt(subscriptionPtr, len);
      check(isSubjectiveContext(*this), Cause::refused,
            "Sockets are only available during subjective execution");
      check(code.flags & CodeRow::isPrivileged, Cause::refused,
            "Service is not allowed to subscribe a socket");
      check(code.flags & ExecutionContext::isLocal, Cause::refused,
            "Service is not allowed to subscribe a socket");
      check(dbMode.sockets, Cause::refused, "Sockets disabled during speculative execution");
      check(psio::validate_strict<UiSubscription>(psio::pssz{}, subscription).ok(),
            Cause::argument, "Malformed arguments to socketSubscribe");
      auto& system = transactionContext.blockContext.systemContext;
      if (!system.uiEvents || !system.uiEvents->enabled() || !system.uiEvents->serveSockets.load())
         return -static_cast<std::int32_t>(wasi_errno_nosys);
      auto socket = system.sockets->get(fd);
      if (!socket)
         return -static_cast<std::int32_t>(wasi_errno_badf);
      auto sink = socket->uiEventSink();
      if (!sink)
         return -static_cast<std::int32_t>(wasi_errno_notsup);
      system.uiEvents->subscribe(std::move(sink),
                                 psio::from_pssz<UiSubscription>(psio::trusted{subscription}));
      return 0;
   }

   uint32_t NativeFunctions::vault(std::uint32_t requestPtr, std::uint32_t len)
   {
      HOST_ENTERS(vault);
      // Who may not ask at all, before the bytes are looked at: the order
      // of the Rust node (native_functions.rs, `vault`)
      check(isSubjectiveContext(*this), Cause::refused,
            "The vault is only available during subjective execution");
      check(code.flags & ExecutionContext::isLocal, Cause::refused,
            "Service is not allowed to ask the node's vault");
      const std::span<const char> request = bytesAt(requestPtr, len);
      // A test node (--insecure-test-mode) has the test vault, and only a
      // test node has: SharedState::setTestVault. The caller's account
      // goes before every name a service gives; x-admin alone has the
      // admin methods (the Rust node: native_functions.rs, `vault`). A
      // tester's chain has one that is not made until the test asks
      // (`testerVault`); until then it answers as a node without a vault.
      if (auto& testVault = transactionContext.blockContext.systemContext.testVault;
          testVault && testVault->made())
      {
         VaultReply reply;
         if (!psio::validate_pssz<VaultRequest>(request).ok())
            reply.error = std::string(vaultNotARequest);
         else
            reply = testVault->handle(code.codeNum.str(), code.codeNum == AccountNumber{"x-admin"},
                                      psio::from_pssz<VaultRequest>(psio::trusted{request}));
         return setResult(*this, psio::to_pssz(reply));
      }
      // This node has no vault yet. It answers as the Rust node's vault
      // answers a service before one is made (psinode-vault: `handle_packed`,
      // and `NodeVault::handle` in the state "none"). Nothing is written and
      // no run is aborted.
      VaultReply reply;
      // Bytes that are no request are told that. (The checked read is the
      // one `psio::from_pssz` of the Rust node is: members that a newer
      // request appends are accepted.)
      if (!psio::validate_pssz<VaultRequest>(request).ok())
         reply.error = std::string(vaultNotARequest);
      else
      {
         const std::string_view method = psio::pssz_view<VaultRequest>(request).method();
         const bool             needsTheVault =
             std::ranges::find(vaultKeyMethods, method) != std::end(vaultKeyMethods);
         if (method == vaultUnlocked)
         {
            // It is not unlocked: the flag is false, and nothing else is said
         }
         else if (needsTheVault || code.codeNum == AccountNumber{"x-admin"})
            // What needs the vault. And whatever else x-admin asks: its own
            // methods make a vault and open it, which this node cannot do
            // yet (there the Rust node answers otherwise)
            reply.error = std::string(vaultNoVault);
         else
            // Not a service's to ask; said before the vault is looked for
            reply.error = std::string(method) + std::string(vaultNotAServicesMethod);
      }
      return setResult(*this, psio::to_pssz(reply));
   }

   std::int64_t NativeFunctions::readFile(std::uint32_t pathPtr,
                                          std::uint32_t pathLen,
                                          std::uint32_t dest,
                                          std::int32_t  destSize)
   {
      HOST_ENTERS(readFile);
      const auto path = bytesAt(pathPtr, pathLen);
      check(isSubjectiveContext(*this), Cause::refused,
            "Files are only available during subjective execution");
      check(code.flags & CodeRow::isPrivileged, Cause::refused,
            "Service is not allowed to read files");
      check(code.flags & ExecutionContext::isLocal, Cause::refused,
            "Service is not allowed to read files");
      // Every way of not reading the file is the same -1 to the service
      std::vector<char> content;
      try
      {
         // (the name is the node's own copy before the file is opened)
         auto file = transactionContext.blockContext.systemContext.mountpoints->open(
             std::string{path.data(), path.size()});

         struct stat stat;
         if (::fstat(file.fd, &stat) < 0)
            return -1;
         // Every size is below 2^31 (the destination rule)
         if (stat.st_size >= std::numeric_limits<std::int32_t>::max())
            return -1;
         content.resize(static_cast<std::size_t>(stat.st_size));
         char*       pos       = content.data();
         std::size_t remaining = content.size();
         while (remaining)
         {
            auto count = ::read(file.fd, pos, remaining);
            if (count <= 0)
               return -1;
            remaining -= count;
            pos += count;
         }
      }
      catch (std::system_error&)
      {
         return -1;
      }
      // (what did not fit is getResult's)
      setResult(*this, std::move(content));
      return deliver(result_value, result_value.size(), dest, destSize);
   }

   namespace
   {
      // The files of a node-local service. They are node state, not chain
      // state, so they exist only where subjective data does.
      FileStore& filesOf(NativeFunctions& self)
      {
         check(isSubjectiveContext(self), Cause::refused,
               "Files are only available during subjective execution");
         check(self.code.flags & ExecutionContext::isLocal, Cause::refused,
               "Service is not allowed to keep files");
         auto& files = self.transactionContext.blockContext.systemContext.files;
         check(!!files, Cause::node, "This node has no file store");
         return *files;
      }
   }  // namespace

   std::int32_t NativeFunctions::fileAppend(std::uint32_t namePtr,
                                            std::uint32_t nameLen,
                                            std::uint32_t dataPtr,
                                            std::uint32_t dataLen)
   {
      HOST_ENTERS(fileAppend);
      const auto name = bytesAt(namePtr, nameLen);
      const auto data = bytesAt(dataPtr, dataLen);
      return filesOf(*this).append(code.codeNum, text(name), data) ? 0 : -1;
   }

   std::int32_t NativeFunctions::fileCommit(std::uint32_t pendingPtr,
                                            std::uint32_t pendingLen,
                                            std::uint32_t namePtr,
                                            std::uint32_t nameLen)
   {
      HOST_ENTERS(fileCommit);
      const auto pending = bytesAt(pendingPtr, pendingLen);
      const auto name    = bytesAt(namePtr, nameLen);
      return filesOf(*this).commit(code.codeNum, text(pending), text(name)) ? 0 : -1;
   }

   std::int32_t NativeFunctions::fileRemove(std::uint32_t namePtr,
                                            std::uint32_t nameLen,
                                            std::uint32_t pending)
   {
      HOST_ENTERS(fileRemove);
      const auto name = bytesAt(namePtr, nameLen);
      return filesOf(*this).remove(code.codeNum, text(name), pending != 0) ? 0 : -1;
   }

   // The size itself; -1 for no file
   std::int64_t NativeFunctions::fileSize(std::uint32_t namePtr,
                                          std::uint32_t nameLen,
                                          std::uint32_t pending)
   {
      HOST_ENTERS(fileSize);
      const auto name = bytesAt(namePtr, nameLen);
      auto       size = filesOf(*this).size(code.codeNum, text(name), pending != 0);
      return size ? static_cast<std::int64_t>(*size) : -1;
   }

   std::int64_t NativeFunctions::fileRead(std::uint32_t namePtr,
                                          std::uint32_t nameLen,
                                          std::uint64_t offset,
                                          std::uint32_t dest,
                                          std::int32_t  destSize)
   {
      HOST_ENTERS(fileRead);
      const auto name = bytesAt(namePtr, nameLen);
      // What one call returns is bounded like any other value a service
      // reads (MAX_FILE_READ of doc/consensus/host-api.json); the
      // destination's size is the length asked for.
      constexpr std::uint32_t maxRead = 8 * 1024 * 1024;
      const std::uint32_t     length =
          destSize == 0 ? maxRead
                        : static_cast<std::uint32_t>(std::min<std::int64_t>(
                              destSize < 0 ? -std::int64_t{destSize} : std::int64_t{destSize},
                              maxRead));
      auto data = filesOf(*this).read(code.codeNum, text(name), offset, length);
      if (!data)
         return -1;
      return deliver(*data, data->size(), dest, destSize);
   }

}  // namespace psibase
