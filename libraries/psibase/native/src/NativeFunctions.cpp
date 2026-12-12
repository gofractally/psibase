#include <psibase/FileStore.hpp>
#include <psibase/NativeFunctions.hpp>

#include <psibase/EventIndexer.hpp>

#include <psibase/ActionContext.hpp>
#include <psibase/Mount.hpp>
#include <psibase/PsizamPolicy.hpp>
#include <psibase/Rpc.hpp>
#include <psibase/Socket.hpp>
#include <psibase/UiEvent.hpp>
#include <psibase/UiEvents.hpp>
#include <psibase/UsageMeter.hpp>
#include <psibase/finally.hpp>
#include <psibase/headerValidation.hpp>
#include <psibase/indexRequests.hpp>
#include <psibase/saturating.hpp>
#include <psibase/serviceEntry.hpp>
#include <psio/to_hex.hpp>

#include <sys/stat.h>
#include <unistd.h>
#include <algorithm>
#include <limits>
#include <random>

// PROBE, not for landing (mail 0272 item 7): with PSIBASE_CALL_SPLIT set,
// where the time of the `call` host function goes. Summed over the calls made
// by the action that Transact runs (depth 2) and printed to stderr when that
// action returns, if it made 1000 calls or more.
#include <chrono>
#include <cstdio>
#include <cstdlib>
namespace
{
   struct CallSplitSums
   {
      std::uint64_t calls = 0, before = 0, run = 0, after = 0, argBytes = 0;
      std::uint64_t nAction = 0, action = 0, nRetval = 0, retval = 0, nResult = 0, result = 0;
      std::uint64_t nFetch = 0, fetch = 0;
      // made by the action itself: the key-value calls of a walk or a read
      std::uint64_t nGet = 0, get = 0, nSeek = 0, seek = 0, nKey = 0, key = 0;
   };
   struct CallSplit
   {
      static bool on()
      {
         static const bool value = std::getenv("PSIBASE_CALL_SPLIT") != nullptr;
         return value;
      }
      static std::uint64_t now()
      {
         return std::chrono::duration_cast<std::chrono::nanoseconds>(
                    std::chrono::steady_clock::now().time_since_epoch())
             .count();
      }
      using Sums = CallSplitSums;
      static inline thread_local Sums sums;
      static inline thread_local int  depth = 0;
      // One host function made at `level`: how often and how long
      struct Host
      {
         std::uint64_t* n     = nullptr;
         std::uint64_t* t     = nullptr;
         std::uint64_t  start = 0;
         Host(int level, std::uint64_t& n_, std::uint64_t& t_)
         {
            if (on() && depth == level)
            {
               n     = &n_;
               t     = &t_;
               start = now();
            }
         }
         ~Host()
         {
            if (n)
            {
               *t += now() - start;
               ++*n;
            }
         }
      };
      static void printKv(double clock)
      {
         auto& s = sums;
         auto  each = [](std::uint64_t t, std::uint64_t n) { return n ? double(t) / n : 0.0; };
         std::fprintf(stderr,
                      "KVSPLIT kvGet_ns=%.1f n=%llu kvGreaterEqual_ns=%.1f n=%llu getKey_ns=%.1f n=%llu "
                      "getResult_ns=%.1f n=%llu clock_read_ns=%.1f\n",
                      each(s.get, s.nGet), (unsigned long long)s.nGet, each(s.seek, s.nSeek),
                      (unsigned long long)s.nSeek, each(s.key, s.nKey), (unsigned long long)s.nKey,
                      each(s.result, s.nResult), (unsigned long long)s.nResult, clock);
      }
      static void print()
      {
         // what reading the clock costs here, for the reader of the numbers
         static const double clock = []
         {
            auto          a = now();
            std::uint64_t x = 0;
            for (int i = 0; i < 100000; ++i)
               x += now();
            return (now() - a + (x & 0)) / 100000.0;
         }();
         auto&  s = sums;
         if (s.calls < 1000)
         {
            if (s.nGet + s.nSeek >= 1000)
               printKv(clock);
            return;
         }
         double c = static_cast<double>(s.calls);
         std::fprintf(stderr,
                      "CALLSPLIT calls=%llu action_bytes=%.0f before_ns=%.1f run_ns=%.1f after_ns=%.1f "
                      "callee:getCurrentAction_ns=%.1f n=%llu callee:getResult_ns=%.1f n=%llu "
                      "callee:setRetval_ns=%.1f n=%llu caller:getResult_ns=%.1f n=%llu "
                      "clock_read_ns=%.1f\n",
                      (unsigned long long)s.calls, s.argBytes / c, s.before / c, s.run / c, s.after / c,
                      s.nAction ? double(s.action) / s.nAction : 0.0, (unsigned long long)s.nAction,
                      s.nFetch ? double(s.fetch) / s.nFetch : 0.0, (unsigned long long)s.nFetch,
                      s.nRetval ? double(s.retval) / s.nRetval : 0.0, (unsigned long long)s.nRetval,
                      s.nResult ? double(s.result) / s.nResult : 0.0, (unsigned long long)s.nResult, clock);
      }
   };
}  // namespace

namespace psibase
{
   // (declared in ExecutionContext.hpp; the comment is where it is used)
   void checkDbAccess(const DbMode& dbMode, DbId db, bool isRead, bool isWrite)
   {
      // An index request reads and writes the events database of its own
      // thread and nothing else of the chain's (one writer a database).
      if (dbMode.indexThread)
      {
         check(*dbMode.indexThread != 0 && eventsThread(db) == std::uint32_t{*dbMode.indexThread},
               "an index service reads and writes the events database of its own thread only");
         return;
      }
      switch (db)
      {
         // The events databases of index threads 1 and up: consensus state
         // that only its index thread writes. Everything else reads one as
         // the block before left it, in any mode but a proof's.
         case DbId::events1:
         case DbId::events2:
         case DbId::events3:
            check(dbMode.isSubjective || dbMode.isSync,
                  "database access disabled during proof verification");
            check(!isWrite, "an events database is written by its index thread only");
            break;
         // Objective databases
         case DbId::native:
         case DbId::service:
            check(dbMode.isSubjective || dbMode.isSync,
                  "database access disabled during proof verification");
            check(!isWrite || !dbMode.isSubjective,
                  "database cannot be written in subjective context");
            check(!isWrite || dbMode.isSync, "database cannot be written in async context");
            break;
         // Subjective databases that follow forks
         case DbId::blockLog:
         case DbId::writeOnly:
            check(!isRead || dbMode.isSubjective,
                  "subjective databases cannot be read in a deterministic context");
            check(!isWrite || dbMode.isSync, "database cannot be written in async context");
            break;
         // Chain independent databases
         case DbId::nativeSubjective:
         case DbId::nativeSession:
         case DbId::subjective:
         case DbId::session:
         case DbId::temporary:
            check(dbMode.isSubjective,
                  "subjective databases cannot be accessed in a deterministic context");
            break;
         // What the node alone writes: the block signatures and the
         // node's records. Read where the block log is read, outside
         // blocks; never written by a service.
         case DbId::blockProof:
         case DbId::blockConfirm:
         case DbId::producerChange:
         case DbId::firstBlock:
         case DbId::deltaReveal:
            check(!isWrite, "database is written by the node only");
            check(!isRead || dbMode.isSubjective,
                  "service may not read this db, or must use another intrinsic");
            break;
         default:
            throw std::runtime_error(
                "service may not read this db, or must use another intrinsic");
      }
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
      // database (psibase/indexRequests.hpp)
      bool inFailedEventsTable(DbId db, std::span<const char> key)
      {
         if (!eventsThread(db))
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
               "the table of failed events is written by the node only");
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
            throw std::runtime_error("database is written by the node only");
         throw std::runtime_error("service may not write this db (" +
                                  std::to_string(static_cast<std::uint32_t>(db)) +
                                  "), or must use another intrinsic");
      }

      void verifyStatusRow(std::span<const char>                key,
                           std::span<const char>                value,
                           std::optional<std::span<const char>> oldValue)
      {
         check(psio::validate_strict<StatusRow>(psio::pssz{}, value).ok(),
               "StatusRow has invalid format");
         // TODO: Verify that only nextConsensus has changed
         auto expectedKey = psio::to_key(statusKey());
         check(key.size() == expectedKey.size() &&
                   !std::memcmp(key.data(), expectedKey.data(), key.size()),
               "StatusRow has incorrect key");
      }

      // A service writes the status row: what it may ask of the consensus
      // (doc/consensus/header-v2.md, L5). A change it asks for is one of the
      // producers: the verify services are the node's to announce, from the
      // state. Its claims are under verify services that the consensus has
      // and the state still has. In a block that announces the verify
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
         const PendingConsensus* oldNext =
             old && old->consensus.next ? &*old->consensus.next : nullptr;
         const PendingConsensus* next = status.consensus.next ? &*status.consensus.next : nullptr;
         if ((!oldNext && !next) || (oldNext && next && oldNext->blockNum == next->blockNum &&
                                     oldNext->consensus == next->consensus))
            return;
         // (One asked for in this block is not announced yet: it may be
         // asked for again, or not at all.)
         check(!(oldNext && oldNext->blockNum != status.current.blockNum), changePending);
         if (!next)
            return;
         const auto& current = status.consensus.current;
         check(!servicesDiffer(current, next->consensus), changesBoth);
         check(!(bc.servicesChangeDue && producersDiffer(current, next->consensus)), changesBoth);
         checkClaims(next->consensus);
         for (auto service : claimedServices(next->consensus))
         {
            auto row = bc.db.kvGet<CodeRow>(CodeRow::db, codeKey(service));
            check(row && (row->flags & CodeRow::isVerify), claimWithoutService);
         }
      }

      // A verify service that a producer's claim names, of the consensus or
      // of the change that is pending, stays one (header-v2.md, L5).
      void checkNoClaimNames(TransactionContext& ctx, AccountNumber service)
      {
         using namespace consensusChange;
         auto& bc = ctx.blockContext;
         if (bc.isGenesisBlock)
            return;
         auto status = bc.db.kvGet<StatusRow>(StatusRow::db, statusKey());
         if (!status)
            return;
         auto named = [&](const Consensus& consensus)
         { return std::ranges::binary_search(claimedServices(consensus), service); };
         check(!named(status->consensus.current) &&
                   !(status->consensus.next && named(status->consensus.next->consensus)),
               serviceOfAClaim);
      }

      void verifyCodeRow(TransactionContext&               ctx,
                         std::span<const char>                key,
                         std::span<const char>                value,
                         std::optional<std::span<const char>> oldValue)
      {
         check(psio::validate_strict<CodeRow>(psio::pssz{}, value).ok(), "CodeRow has invalid format");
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
         if (oldIsAuth && !isAuth)
            checkNoClaimNames(ctx, code.codeNum());
         if (oldIsAuth || isAuth)
         {
            ctx.blockContext.modifiedAuthAccounts.insert(code.codeNum());
         }
         //ctx.incCode(code.codeHash(), code.vmType(), code.vmVersion(), 1);
         auto expected_key = psio::to_key(codeKey(code.codeNum()));
         check(key.size() == expected_key.size() &&
                   !std::memcmp(key.data(), expected_key.data(), key.size()),
               "CodeRow has incorrect key");
      }

      void verifyRemoveCodeRow(TransactionContext& ctx,
                               std::span<const char>  key,
                               std::span<const char>  value)
      {
         auto code = psio::pssz_view<CodeRow>(value);
         if (code.flags() & CodeRow::isVerify)
         {
            checkNoClaimNames(ctx, code.codeNum());
            ctx.blockContext.modifiedAuthAccounts.insert(code.codeNum());
         }
         //ctx.incCode(code.codeHash(), code.vmType(), code.vmVersion(), -1);
      }

      void verifyCodeByHashRow(std::span<const char> key, std::span<const char> value)
      {
         check(psio::validate_strict<CodeByHashRow>(psio::pssz{}, value).ok(),
               "CodeByHashRow has invalid format");
         // TODO: use a view here instead of unpacking to a rich object
         auto code =
             psio::from_pssz<CodeByHashRow>(psio::trusted{value});
         auto codeHash = sha256(code.code.data(), code.code.size());
         check(code.codeHash == codeHash, "CodeByHashRow has incorrect codeHash");
         auto expected_key = psio::to_key(code.key());
         check(key.size() == expected_key.size() &&
                   !memcmp(key.data(), expected_key.data(), key.size()),
               "CodeByHashRow has incorrect key");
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
         if (code.vmType() != 0)
            return;
         std::span<const char> bytes = psio::bytes(code.code());
         // The caller counts this write as database time. What admitCode
         // does unbilled (compiling) is no more database time than it is
         // billed time.
         const auto billed = context.getBillableTime();
         const auto start  = std::chrono::steady_clock::now();
         context.admitCode(code.codeHash(), {bytes.data(), bytes.size()}, code.vmVersion(),
                           local);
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
               "ConfigRow has invalid format");
         auto row = psio::from_pssz<ConfigRow>(psio::trusted{value});
         auto expected_key = psio::to_key(row.key());
         check(key.size() == expected_key.size() &&
                   !memcmp(key.data(), expected_key.data(), key.size()),
               "ConfigRow has incorrect key");

         // Both of these are on the conservative side for the storage engine. The actual
         // max values are odd.
         check(row.maxKeySize <= 128, "maxKeySize too big for the storage engine");
         check(row.maxValueSize <= (15 << 20), "maxValueSize too big for the storage engine");
         // A block is sent to peers as one message, which they refuse above
         // 16 MiB; a block may run over maxBlockSize by its subjective data
         // and header.
         check(row.maxBlockSize >= 1024, "maxBlockSize too small to make progress");
         check(row.maxBlockSize <= (8 << 20), "maxBlockSize too big to send to peers");
         // A node keeps a block's events, of every kind together, in one
         // buffer whose offsets are 32 bits, reserved for every event at
         // its largest (about 2.6 KB): 2^20 events is 2.7 GB of address
         // space for a block's buffer, of which only what is emitted is
         // ever memory. (The count itself is not the bound any more: a
         // block of more than 65536 events is indexed with 32 bits.)
         check(std::uint64_t{row.maxUiEvents} + row.maxHistoryEvents <= (1u << 20),
               "maxUiEvents and maxHistoryEvents too big");
         // The limits on calls (gofractally/psibase#2409): no deeper than
         // a trace can be encoded, and no lower than the transaction that
         // sets them again needs, whoever writes the row.
         if (auto error = row.callLimitsError())
            abortMessage(error);
      }

      void verifyWasmConfigRow(NativeTableNum     table,
                               std::span<const char> key,
                               std::span<const char> value)
      {
         check(psio::validate_strict<WasmConfigRow>(psio::pssz{}, value).ok(),
               "WasmConfigRow has invalid format");
         auto row =
             psio::from_pssz<WasmConfigRow>(psio::trusted{value});
         auto expected_key = psio::to_key(row.key(table));
         check(key.size() == expected_key.size() &&
                   !memcmp(key.data(), expected_key.data(), key.size()),
               "WasmConfigRow has incorrect key");
         // How many services an execution other than a transaction may
         // call, and calls in another run mode inside a transaction: at
         // least one, and no more than every node can give memory to
         // (WasmConfigRow::executionMemorySlots), whoever writes the row.
         if (auto error = row.executionMemoriesError())
            abortMessage(error);
         // Reject an unusable execution policy while the privileged write can
         // still fail, rather than accepting a row that prevents its repair.
         // No member above the lowest absolute limit of any supported
         // engine (vmOptionCeilings): above it, nodes on different engines
         // would not accept the same code.
         checkVMOptionCeilings(row.vmOptions);
         static_cast<void>(NativeVMOptions{row.vmOptions});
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
         check(psio::validate_strict<CodeRow>(psio::pssz{}, value).ok(), "CodeRow has invalid format");
         auto code         = psio::pssz_view<CodeRow>(value);
         auto expected_key = psio::to_key(codeKey(code.codeNum()));
         check(key.size() == expected_key.size() &&
                   !std::memcmp(key.data(), expected_key.data(), key.size()),
               "CodeRow has incorrect key");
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
               "ScheduledSnapshotRow has invalid format");
         auto row = psio::from_pssz<ScheduledSnapshotRow>(
             psio::trusted{value});
         auto expected_key = psio::to_key(row.key());
         check(key.size() == expected_key.size() &&
                   !memcmp(key.data(), expected_key.data(), key.size()),
               "ScheduledSnapshotRow has incorrect key");
      }

      void verifySocketRow(TransactionContext& tc, std::span<const char> key, std::span<const char> value)
      {
         auto existing = tc.blockContext.db.kvGetRaw(DbId::nativeSession, key);
         if (!existing)
            abortMessage("Cannot write a new socket");
         auto old = psio::pssz_view<SocketRow>(
             std::span<const char>{*existing});
         check(psio::validate_strict<SocketRow>(psio::pssz{}, value).ok(),
               "SocketRow has invalid format");
         auto row =
             psio::pssz_view<SocketRow>(value);
         if (old.fd() != row.fd())
            abortMessage("SocketRow has incorrect key");

         if (auto oldInfo = get_if<WebSocketInfo>(old.info()))
         {
            if (auto newInfo = get_if<P2PSocketInfo>(row.info()))
            {
               if (oldInfo->endpoint() == newInfo->endpoint() && oldInfo->tls() == newInfo->tls())
               {
                  auto err = tc.blockContext.db.socketEnableP2P(
                      row.fd(), *tc.blockContext.systemContext.sockets, tc.ownedSockets);
                  if (err != 0)
                     abortMessage("Socket cannot enable P2P: " + std::to_string(err));
                  return;
               }
            }
         }
         if (old.info() != row.info())
         {
            abortMessage("Invalid update to SocketRow");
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
               "HostConfigRow has invalid format");
         auto expected_key = psio::to_key(hostConfigKey());
         check(key.size() == expected_key.size() &&
                   !memcmp(key.data(), expected_key.data(), key.size()),
               "HostConfigRow has incorrect key");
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
               "PendingShutdownRow has invalid format");
         auto expected_key = psio::to_key(pendingShutdownKey());
         check(key.size() == expected_key.size() &&
                   !memcmp(key.data(), expected_key.data(), key.size()),
               "PendingShutdownRow has incorrect key");
         context.blockContext.db.setCallbackFlags(DatabaseCallbacks::shutdownFlag);
      }

      void verifyTimerRow(Database& db, std::span<const char> key, std::span<const char> value)
      {
         if (psio::validate_pssz<TimerRow>(value).ok())
         {
            db.setCallbackFlags(DatabaseCallbacks::runQueueFlag);
         }
      }

      void verifyWriteConstrained(TransactionContext&               context,
                                  std::span<const char>                key,
                                  std::span<const char>                value,
                                  std::optional<std::span<const char>> existing)
      {
         NativeTableNum table;
         check(key.size() >= sizeof(table), "Unrecognized key in nativeConstrained");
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
               throw std::runtime_error(*refusal);
         }
         else
            throw std::runtime_error("Unrecognized key in nativeConstrained");
      }

      void verifyWriteSubjective(Database& db, std::span<const char> key, std::span<const char> value)
      {
         NativeTableNum table;
         check(key.size() >= sizeof(table), "Unrecognized key in nativeSubjective");
         table = nativeTableOf(key);
         if (table == notifyTable)
            verifySubjectiveNotifyTableRow(db, key, value);
         else if (table == codeTable)
            verifySubjectiveCodeRow(key, value);
         else if (table == codeByHashTable)
            verifyCodeByHashRow(key, value);
         else if (table == runTable)
            verifySubjectiveRunTableRow(db, key, value);
         else
            throw std::runtime_error("Unrecognized key in nativeSubjective");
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
         check(key.size() >= sizeof(table), "Unrecognized key in nativeSession");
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
         else
            throw std::runtime_error("Unrecognized key in nativeSession");
         return true;
      }

      // The tables of `native` a service writes: the ones
      // verifyWriteConstrained has a check for. Every other table is the
      // node's alone (the rows of the commits to delta sets, 25 and 26:
      // doc/consensus/delta-set-attestation.md, section 9) or is not a
      // table of this database: a service neither puts nor removes there.
      bool serviceWrittenNativeTable(NativeTableNum table)
      {
         return table == statusTable || table == codeTable || table == codeByHashTable ||
                table == configTable || table == transactionWasmConfigTable ||
                table == proofWasmConfigTable || table == notifyTable ||
                table == scheduledSnapshotTable || table == indexConfigTable;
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
         check(key.size() >= sizeof(table), "Unrecognized key in nativeConstrained");
         table = nativeTableOf(key);
         check(serviceWrittenNativeTable(table), "Unrecognized key in nativeConstrained");
         if (table == codeTable)
            verifyRemoveCodeRow(context, key, value);
         else if (table == codeByHashTable)
            verifyRemoveCodeByHashRow(context, key, value);
      }

      uint32_t clearResult(NativeFunctions& self)
      {
         self.result_key.clear();
         self.result_value.clear();
         return -1;
      }

      uint32_t setResult(NativeFunctions& self, std::vector<char> result)
      {
         self.result_key.clear();
         self.result_value = std::move(result);
         return self.result_value.size();
      }

      uint32_t setResult(NativeFunctions& self, const std::optional<std::span<const char>>& o)
      {
         if (!o)
            return clearResult(self);
         self.result_key.clear();
         self.result_value.assign(o->begin(), o->end());
         return self.result_value.size();
      }

      uint32_t setResult(NativeFunctions& self, const std::optional<Database::KVResult>& o)
      {
         if (!o)
            return clearResult(self);
         self.result_key.assign(o->key.begin(), o->key.end());
         self.result_value.assign(o->value.begin(), o->value.end());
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
               "DeltaCommitRow has invalid format");
         auto row          = psio::from_pssz<DeltaCommitRow>(psio::trusted{value});
         auto expected_key = psio::to_key(row.key());
         check(key.size() == expected_key.size() &&
                   !std::memcmp(key.data(), expected_key.data(), key.size()),
               "DeltaCommitRow has incorrect key");
      }

      void verifyDeltaAttestRow(std::span<const char> key, std::span<const char> value)
      {
         check(psio::validate_strict<DeltaAttestRow>(psio::pssz{}, value).ok(),
               "DeltaAttestRow has invalid format");
         auto expected_key = psio::to_key(deltaAttestKey());
         check(key.size() == expected_key.size() &&
                   !std::memcmp(key.data(), expected_key.data(), key.size()),
               "DeltaAttestRow has incorrect key");
      }
   }  // namespace

   // A row of `native` that reaches the store without a block that writes
   // it (NativeFunctions.hpp). The tables are those of
   // verifyWriteConstrained and the two the node alone writes; each is
   // held to the write check of its table, whose text this throws as it
   // is. Of the code table that is the form and the key (what
   // verifyCodeRow adds needs the block: which auth services it changed).
   void verifyNativeRowOfDelta(std::span<const char> key, std::span<const char> value)
   {
      NativeTableNum table;
      check(key.size() >= sizeof(table), "Unrecognized key in nativeConstrained");
      table = nativeTableOf(key);
      if (table == statusTable)
         verifyStatusRow(key, value, std::nullopt);
      else if (table == codeTable)
         verifySubjectiveCodeRow(key, value);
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
            throw std::runtime_error(*refusal);
      }
      else if (table == deltaCommitTable)
         verifyDeltaCommitRow(key, value);
      else if (table == deltaAttestTable)
         verifyDeltaAttestRow(key, value);
      else
         throw std::runtime_error("Unrecognized key in nativeConstrained");
   }

   void verifyNativeRemovalOfDelta(std::span<const char> key)
   {
      NativeTableNum table;
      check(key.size() >= sizeof(table), "Unrecognized key in nativeConstrained");
      table = nativeTableOf(key);
      check(serviceWrittenNativeTable(table) || table == deltaCommitTable ||
                table == deltaAttestTable,
            "Unrecognized key in nativeConstrained");
   }

   // An index service (DbMode::indexThread;
   // rust/node/psinode-native/INDEX-THREADS.md, "Host calls"): every host
   // function begins here. A function it may not call fails the event; one
   // it may call is paid in gas before anything of the call is looked at,
   // and its bytes inside it (chargeBytes). Nothing for any other
   // execution: one test of the mode.
#define INDEX_SERVICE_ENTERS(name)                                       \
   do                                                                    \
   {                                                                     \
      if (dbMode.indexThread) [[unlikely]]                               \
      {                                                                  \
         static constexpr index_gas::Rule rule = index_gas::rule(#name); \
         indexEnter(#name, rule);                                        \
      }                                                                  \
   } while (false)

   void NativeFunctions::indexEnter(std::string_view name, index_gas::Rule rule)
   {
      if (rule.refused)
         throw std::runtime_error(name == "call"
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
         throw std::runtime_error("the event is out of gas");
   }

   void NativeFunctions::chargeBytes(std::uint64_t bytes)
   {
      if (dbMode.indexThread) [[unlikely]]
         chargeGas(bytes * index_gas::hostByte);
   }

   uint32_t NativeFunctions::getResult(std::span<char> dest, uint32_t offset)
   {
      INDEX_SERVICE_ENTERS(getResult);
      CallSplit::Host splitHost{1, CallSplit::sums.nResult, CallSplit::sums.result};
      CallSplit::Host splitFetch{2, CallSplit::sums.nFetch, CallSplit::sums.fetch};
      chargeBytes(std::min(result_value.size(), dest.size()));
      if (offset < result_value.size() && dest.size())
         memcpy(dest.data(), result_value.data() + offset,
                std::min(result_value.size() - offset, dest.size()));
      return result_value.size();
   }

   uint32_t NativeFunctions::getKey(std::span<char> dest)
   {
      INDEX_SERVICE_ENTERS(getKey);
      CallSplit::Host splitHost{1, CallSplit::sums.nKey, CallSplit::sums.key};
      chargeBytes(std::min(result_key.size(), dest.size()));
      if (!result_key.empty())
         memcpy(dest.data(), result_key.data(), std::min(result_key.size(), dest.size()));
      return result_key.size();
   }

   void NativeFunctions::writeConsole(std::span<const char> str)
   {
      INDEX_SERVICE_ENTERS(writeConsole);
      chargeBytes(str.size());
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

   void NativeFunctions::abortMessage(std::span<const char> str)
   {
      INDEX_SERVICE_ENTERS(abortMessage);
      auto& tc      = transactionContext;
      auto  message = "service '" + code.codeNum.str() +
                      "' aborted with message: " + std::string(str.data(), str.size());
      // For the call that reached this service (NativeFunctions::call)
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

   int32_t NativeFunctions::clockTimeGet(uint32_t                                  id,
                                         psizam::detail::argument_proxy<uint64_t*> time)
   {
      INDEX_SERVICE_ENTERS(clockTimeGet);
      check(isSubjectiveContext(*this), "clockGetTime cannot be called in a deterministic context");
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
      *time = result.count();
      return 0;
   }

   void NativeFunctions::getRandom(std::span<char> dest)
   {
      INDEX_SERVICE_ENTERS(getRandom);
      check(isSubjectiveContext(*this), "getRandom cannot be called in a deterministic context");
      std::random_device rng;
      std::ranges::generate(dest, [&] { return rng(); });
   }

   void NativeFunctions::sha256(std::span<const char>                        data,
                                psizam::detail::argument_proxy<Checksum256*> out)
   {
      INDEX_SERVICE_ENTERS(sha256);
      // sha256Byte for each byte of the input, in place of hostByte, and
      // nothing for the 32 bytes written
      if (dbMode.indexThread) [[unlikely]]
      {
         std::uint64_t gas;
         if (__builtin_mul_overflow(std::uint64_t{data.size()}, index_gas::sha256Byte, &gas))
            gas = std::numeric_limits<std::uint64_t>::max();
         chargeGas(gas);
      }
      // No check of the run's mode: the answer depends on the caller's
      // memory alone. `out` is the proxy's own copy, written back to the
      // caller's memory when the call returns, so an input that overlaps
      // the digest is read whole first.
      *out = psibase::sha256(data.data(), data.size());
   }

   namespace
   {
      // A (pointer, length) pair of the caller's memory that a host
      // function was given as two integers
      std::span<const char> callerBytes(NativeFunctions& self, std::uint32_t ptr, std::uint32_t len)
      {
         check(self.callerSpan != nullptr,
               "the engine gives a host function no way to read the caller's memory");
         return self.callerSpan(self, ptr, len);
      }
   }  // namespace

   std::uint32_t NativeFunctions::indexEvent(std::uint64_t gas,
                                             std::uint32_t thread,
                                             std::uint64_t service,
                                             std::uint32_t keyPtr,
                                             std::uint32_t keyLen,
                                             std::uint32_t valuePtr,
                                             std::uint32_t valueLen,
                                             std::uint32_t flags)
   {
      INDEX_SERVICE_ENTERS(indexEvent);
      // As emitEvent: nothing a service can observe here differs between
      // nodes. The number returned is the request's place among the
      // block's index requests.
      transactionContext.failIfAborting();
      check(!dbMode.isSubjective && dbMode.isSync && !dbMode.indexThread,
            "index requests can only be made by a transaction");
      // The key and the value are spans of the caller's memory, and both
      // are held to it before the numbers of the call are looked at: the
      // value's too when the request is a tombstone, whose value is not
      // read. (The Rust node checks every span argument as a call's
      // arguments are loaded, before the function is entered. That such a
      // call is refused is consensus; which of two broken rules it is
      // refused for is not.)
      const auto key        = callerBytes(*this, keyPtr, keyLen);
      const auto valueBytes = callerBytes(*this, valuePtr, valueLen);
      if (auto refusal = indexRequestRefusal(thread, gas, keyLen, valueLen, flags))
         throw std::runtime_error(*refusal);
      std::optional<std::span<const char>> value;
      if (!(flags & indexTombstone))
         value = valueBytes;
      return transactionContext.blockContext.emitIndexEvent(code.codeNum, gas, thread,
                                                            AccountNumber{service}, key, value);
   }

   void NativeFunctions::indexSetRoot(std::uint32_t rootPtr, std::uint32_t rootLen)
   {
      INDEX_SERVICE_ENTERS(indexSetRoot);
      auto& block = transactionContext.blockContext;
      check(dbMode.indexThread.has_value(), "a root is reported on an index thread only");
      check(block.indexCannotFail, "only an index service that cannot fail reports a root");
      check(rootLen == 32, "a root is 32 bytes");
      const auto  root = callerBytes(*this, rootPtr, rootLen);
      Checksum256 value;
      std::memcpy(value.data(), root.data(), value.size());
      // One tree, one root: the chain's root service's. What another
      // service reports is not kept.
      if (block.indexRootService == code.codeNum)
         block.indexRoot = value;
   }

   std::uint64_t NativeFunctions::indexGasStated()
   {
      INDEX_SERVICE_ENTERS(indexGasStated);
      // The same on every node: it is what the transaction's own
      // indexEvent calls said.
      check(!dbMode.isSubjective && dbMode.isSync && !dbMode.indexThread,
            "the gas of index requests is a transaction's");
      check(code.flags & CodeRow::isPrivileged, "indexGasStated requires privileges");
      return transactionContext.blockContext.indexGasStated;
   }

   void NativeFunctions::setMaxCpuTime(uint64_t nanoseconds)
   {
      INDEX_SERVICE_ENTERS(setMaxCpuTime);
      check(code.flags & CodeRow::isPrivileged, "setMaxCpuTime requires privileges");
      clearResult(*this);
      // Ensure no overflow by capping the value. The exact value is not visible to
      // wasm and does not affect consensus and there's no way a transaction can
      // run for 300 years.
      if (transactionContext.blockContext.isProducing)
         transactionContext.setWatchdog(saturatingCast<RunClock::duration>(
             std::chrono::duration<std::uint64_t, std::nano>(nanoseconds)));
   }

   uint32_t NativeFunctions::getCurrentAction()
   {
      INDEX_SERVICE_ENTERS(getCurrentAction);
      CallSplit::Host splitHost{2, CallSplit::sums.nAction, CallSplit::sums.action};
      auto packed = psio::to_pssz(currentActContext->action);
      chargeBytes(packed.size());
      return setResult(*this, std::move(packed));
   }

   namespace
   {
      // The one call an index service makes, answered by the node
      // (rust/node/psinode-native/INDEX-THREADS.md, "The standard
      // database"): the call every service's library makes for its standard
      // database, db::open. The service does not know what thread it is on;
      // it sees its standard database as any service does, and only the node
      // knows that it is the events database of the thread.
      //
      // The handle is of the thread's events database, under the prefix the
      // service asked for, by db's own rule (standardOpenRefusal). The
      // service takes it with importHandles, as after any call to db::open.
      // Every other call fails the event: to another service, to another
      // action of db, as another sender, with flags, or for any database
      // but `service`.
      std::uint32_t standardOpen(NativeFunctions&      self,
                                 std::span<const char> data,
                                 std::uint64_t         flagsRaw,
                                 std::uint32_t         thread)
      {
         static constexpr const char*   refused   = "an index service cannot call another service";
         static constexpr AccountNumber dbService = AccountNumber{"db"};
         auto&                          tc        = self.transactionContext;
         self.chargeBytes(data.size());
         check(psio::validate_strict<Action>(psio::pssz{}, data).ok(), "call: invalid data format");
         auto act = psio::from_pssz<Action>(psio::trusted{data});
         check(act.service == dbService && act.method == MethodNumber{"open"}, refused);
         check(static_cast<CallFlags>(flagsRaw) == CallFlags::none, refused);
         auto caller = self.code.codeNum;
         check(act.sender == caller, "service is not authorized to call as another sender");
         std::tuple<std::uint32_t, std::vector<char>, std::uint8_t> args;
         try
         {
            args = psio::from_pssz<std::tuple<std::uint32_t, std::vector<char>, std::uint8_t>>(
                act.rawData);
         }
         catch (...)
         {
            throw std::runtime_error("invalid argument encoding for open");
         }
         auto& [db, prefix, mode] = args;
         if (db != static_cast<std::uint32_t>(DbId::service))
            throw std::runtime_error(caller.str() + " cannot open db " + std::to_string(db) +
                                     ": an index service has its standard database only");
         check(prefix.size() <= tc.config.maxKeySize, "key is too big");
         if (auto refusal = standardOpenRefusal(caller, prefix, mode))
            throw std::runtime_error(*refusal);
         // As db would leave it: one exported handle, the caller's to import
         tc.exportedHandles.clear();
         tc.importedHandles.clear();
         tc.importedHandles.push_back(
             Bucket{eventsDb(thread), std::move(prefix), static_cast<KvMode>(mode)});
         return setResult(self, psio::to_pssz(std::uint32_t{0}));
      }
   }  // namespace

   uint32_t NativeFunctions::call(std::span<const char> data, std::uint64_t flagsRaw)
   {
      INDEX_SERVICE_ENTERS(call);
      // An index service is alone with its database: its gas is counted in
      // its own instance, and what it stores depends on nothing else.
      if (dbMode.indexThread)
         return standardOpen(*this, data, flagsRaw, *dbMode.indexThread);
      const bool    split         = CallSplit::on();
      const auto    splitStart    = split ? CallSplit::now() : 0;
      std::uint64_t splitRunStart = 0, splitRunEnd = 0;
      if (split)
         ++CallSplit::depth;
      auto splitDone = psibase::finally{[&]
      {
         if (!split)
            return;
         auto& s = CallSplit::sums;
         if (CallSplit::depth == 2 && splitRunEnd)
         {
            ++s.calls;
            s.before += splitRunStart - splitStart;
            s.run += splitRunEnd - splitRunStart;
            s.argBytes += data.size();
            s.after += CallSplit::now() - splitRunEnd;
         }
         if (--CallSplit::depth == 0)
         {
            if (s.calls >= 1000 || s.nGet + s.nSeek >= 1000)
               CallSplit::print();
            s = {};
         }
      }};
      auto& transactionStack = currentActContext->transactionContext.remainingStack;
      auto  saved            = transactionStack;
      auto  restoreStack     = psibase::finally{[&] { transactionStack = saved; }};
      auto remainingStack = currentExecContext->remainingStack();
      check(remainingStack >= VMOptions::stack_usage_for_call, "stack overflow");
      remainingStack -= VMOptions::stack_usage_for_call;
      currentActContext->transactionContext.remainingStack = remainingStack;
      auto callOpen = currentActContext->transactionContext.enterCall();

      // TODO: don't unpack rawData
      check(psio::validate_strict<Action>(psio::pssz{}, data).ok(), "call: invalid data format");
      auto flags = static_cast<CallFlags>(flagsRaw);
      if (flags == CallFlags::runModeRpc || flags == CallFlags::runModeCallback)
      {
         check(dbMode.isSync && !dbMode.isSubjective, "Can only change run mode in a transaction");
      }
      else if (flags != CallFlags::none)
      {
         abortMessage("Invalid call flags: " + std::to_string(flagsRaw));
      }
      auto act         = psio::from_pssz<Action>(psio::trusted{data});
      auto callerFlags = code.flags;
      if (act.sender != code.codeNum)
      {
         check((code.flags & CodeRow::isPrivileged) != 0,
               "service is not authorized to call as another sender");
         callerFlags |= ExecutionContext::callerSudo;
      }

      auto& tc = transactionContext;
      // Once a service has aborted, its callers can read and can replace
      // the error. They cannot call anything.
      tc.failIfAborting();

      // Runs the call. True if the called service aborted, or returned
      // after something below it had: the caller is then told, with what
      // the service passed to abortMessage (nothing, if it only returned).
      auto run = [&](ActionTrace& trace)
      {
         if (split)
            splitRunStart = CallSplit::now();
         auto splitRunDone = psibase::finally{[&]
         {
            if (split)
               splitRunEnd = CallSplit::now();
         }};
         if (!tc.returnAborts)
         {
            tc.execCalledAction(callerFlags, act, trace, flags);
            return false;
         }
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
            tc.aborting     = true;
            return true;
         }
         if (tc.aborting)
         {
            tc.abortError.clear();
            return true;
         }
         return false;
      };
      auto aborted = [&]
      {
         // -size(error) - 1: negative says this is the error and not the
         // result, and an empty error (-1) is not an empty result (0).
         setResult(*this, std::vector<char>(tc.abortError));
         return static_cast<std::uint32_t>(-static_cast<std::int32_t>(result_value.size()) - 1);
      };

      if (!tc.tracing)
      {
         // No trace: the call leaves nothing behind but its result, which
         // is handed on, not copied.
         ActionTrace untraced;
         if (run(untraced))
            return aborted();
         setResult(*this, std::move(untraced.rawRetval));
         return result_value.size();
      }
      currentActContext->actionTrace.innerTraces.push_back({ActionTrace{}});
      auto& inner_action_trace =
          std::get<ActionTrace>(currentActContext->actionTrace.innerTraces.back().inner);
      // TODO: avoid reserialization
      if (run(inner_action_trace))
         return aborted();
      setResult(*this, inner_action_trace.rawRetval);

      return result_value.size();
   }

   void NativeFunctions::setRetval(std::span<const char> data)
   {
      INDEX_SERVICE_ENTERS(setRetval);
      CallSplit::Host splitHost{2, CallSplit::sums.nRetval, CallSplit::sums.retval};
      chargeBytes(data.size());
      currentActContext->actionTrace.rawRetval.assign(data.begin(), data.end());
      clearResult(*this);
   }

   uint32_t NativeFunctions::kvOpen(uint32_t dbRaw, std::span<const char> prefix, uint32_t mode)
   {
      INDEX_SERVICE_ENTERS(kvOpen);
      check(prefix.size() <= transactionContext.config.maxKeySize, "key is too big");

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
            abortMessage("invalid mode");
      }

      if (!(code.flags & CodeRow::isPrivileged))
      {
         abortMessage("service may not open databases");
      }

      // The run mode's rule, the same one every use of the handle is held
      // to (gofractally/psibase#2416)
      checkDbAccess(dbMode, db, isRead, isWrite);
      if (db == DbId::nativeSubjective || db == DbId::nativeSession || db == DbId::subjective ||
          db == DbId::session || db == DbId::temporary)
      {
         check(code.flags & ExecutionContext::isLocal, "service may not open this db");
      }

      return static_cast<std::uint32_t>(
          buckets.open(db, std::vector(prefix.begin(), prefix.end()), static_cast<KvMode>(mode),
                       transactionContext.getWasmConfig().maxHandles));
   }

   uint32_t NativeFunctions::kvOpenAt(uint32_t handle, std::span<const char> prefix, uint32_t mode)
   {
      INDEX_SERVICE_ENTERS(kvOpenAt);
      const auto& bucket    = buckets[static_cast<KvHandle>(handle)];
      auto        newPrefix = bucket.key(prefix);
      check(newPrefix.size() <= transactionContext.config.maxKeySize, "key is too big");
      check((static_cast<std::uint32_t>(bucket.mode) & mode) == mode,
            "Cannot increase permissions");

      return static_cast<std::uint32_t>(
          buckets.open(bucket.db, newPrefix, static_cast<KvMode>(mode),
                       transactionContext.getWasmConfig().maxHandles));
   }

   void NativeFunctions::kvClose(uint32_t handle)
   {
      INDEX_SERVICE_ENTERS(kvClose);
      buckets.close(static_cast<KvHandle>(handle));
   }

   void NativeFunctions::exportHandles(std::span<const char> data)
   {
      INDEX_SERVICE_ENTERS(exportHandles);
      using Handles = std::vector<KvHandle>;
      check(psio::validate_strict<Handles>(psio::pssz{}, data).ok(), "Expected list of handles");
      auto handles = psio::pssz_view<Handles>{data};
      check(handles.size() <= transactionContext.getWasmConfig().maxHandles,
            "Too many handles exported");
      transactionContext.exportedHandles.clear();
      transactionContext.exportedHandles.reserve(handles.size());
      for (auto handle : handles)
      {
         transactionContext.exportedHandles.push_back(buckets[handle]);
      }
   }

   uint32_t NativeFunctions::importHandles()
   {
      INDEX_SERVICE_ENTERS(importHandles);
      return setResult(*this,
                       psio::to_pssz(buckets.add(std::move(transactionContext.importedHandles),
                                                 transactionContext.getWasmConfig().maxHandles)));
   }

   void NativeFunctions::kvPut(uint32_t              handle,
                               std::span<const char> key,
                               std::span<const char> value)
   {
      INDEX_SERVICE_ENTERS(kvPut);
      chargeBytes(key.size() + value.size());
      // Nothing a caller does after an abort can last
      transactionContext.failIfAborting();
      timeDbVoid(
          *this,
          [&]
          {
             clearResult(*this);
             const auto& bucket = buckets[static_cast<KvHandle>(handle)];
             if (!bucket.isWrite())
                abortMessage("Cannot write to this db handle " + bucket.to_string());
             checkHandleWrite(*this, bucket);
             auto fullKey  = bucket.key(key);
             auto bucketDb = bucket.db;
             check(fullKey.size() <= transactionContext.config.maxKeySize, "key is too big");
             check(value.size() <= transactionContext.config.maxValueSize, "value is too big");
             checkNotFailedEventsTable(bucketDb, fullKey);
             auto w = getDbWrite(*this, bucketDb, fullKey);
             if (w.chargeable)
             {
                // What the row is billed as is counted here and nowhere
                // else (doc/consensus/storage-billing.md): a fixed
                // function of the two sizes, the same on every chain.
                // Nothing is read from the chain's configuration for it.
                auto& usage = transactionContext.storageUsage;
                auto  cost  = storageCost(fullKey.size(), value.size());
                if (w.refundable)
                {
                   auto existing = database.kvGetRaw(bucketDb, fullKey);
                   if (existing)
                   {
                      auto old = storageCost(fullKey.size(), existing->size());
                      if (cost > old)
                         usage.objectiveAdded += cost - old;
                      else
                         usage.objectiveRemoved += old - cost;
                   }
                   else
                      usage.objectiveAdded += cost;
                   // nativeConstrained is both refundable and chargeable
                   if (bucketDb == DbId::native)
                   {
                      verifyWriteConstrained(transactionContext, fullKey,
                                             {value.data(), value.size()}, existing);
                      admitStoredCode(transactionContext, fullKey, {value.data(), value.size()}, false);
                   }
                }
                else
                {
                   // The write-only database: the row a put replaces is
                   // never read, so every put is a new row.
                   usage.writeOnlyAdded += cost;
                }
             }
             else if (bucketDb == DbId::nativeSubjective)
             {
                verifyWriteSubjective(database, fullKey, {value.data(), value.size()});
                admitStoredCode(transactionContext, fullKey, {value.data(), value.size()}, true);
                noteRunPosted(transactionContext, fullKey);
             }
             else if (bucketDb == DbId::nativeSession)
             {
                if (!verifyWriteSession(*this, fullKey,
                                        {value.data(), value.size()}))
                   return;
             }
             database.kvPutRaw(bucketDb, {fullKey.data(), fullKey.size()},
                               {value.data(), value.size()});
          });
   }

   void NativeFunctions::kvRemove(uint32_t handle, std::span<const char> key)
   {
      INDEX_SERVICE_ENTERS(kvRemove);
      chargeBytes(key.size());
      transactionContext.failIfAborting();
      timeDbVoid(*this,
                 [&]
                 {
                    clearResult(*this);
                    const auto& bucket = buckets[static_cast<KvHandle>(handle)];
                    if (!bucket.isWrite())
                       abortMessage("Cannot write to this db handle " + bucket.to_string());
                    checkHandleWrite(*this, bucket);
                    auto fullKey  = bucket.key(key);
                    auto bucketDb = bucket.db;
                    checkNotFailedEventsTable(bucketDb, fullKey);
                    auto w = getDbWrite(*this, bucketDb, fullKey);
                    if (w.refundable)
                    {
                       if (auto existing = database.kvGetRaw(bucketDb, fullKey))
                       {
                          // (refused before it is counted)
                          if (bucketDb == DbId::native)
                          {
                             verifyRemoveConstrained(transactionContext, fullKey, *existing);
                          }
                          transactionContext.storageUsage.objectiveRemoved +=
                              storageCost(fullKey.size(), existing->size());
                       }
                    }
                    if (bucketDb == DbId::nativeSubjective)
                       noteRunRemoved(transactionContext, fullKey);
                    database.kvRemoveRaw(bucketDb, fullKey);
                 });
   }

   uint32_t NativeFunctions::kvGet(uint32_t handle, std::span<const char> key)
   {
      INDEX_SERVICE_ENTERS(kvGet);
      CallSplit::Host splitHost{1, CallSplit::sums.nGet, CallSplit::sums.get};
      return timeDb(  //
          *this,
          [&]
          {
             const auto& bucket = buckets[static_cast<KvHandle>(handle)];
             if (!bucket.isRead())
                abortMessage("Cannot read from this db handle " + bucket.to_string());
             checkHandleRead(*this, bucket);
             auto fullKey = bucket.key(key);
             auto result  = database.kvGetRaw(bucket.db, fullKey);
             if (result && erasedFailedEvent(*this, bucket.db, fullKey, *result))
                result.reset();
             auto bytes = key.size() + (result ? result->size() : 0);
             auto found = setResult(*this, result);
             chargeBytes(bytes);
             return found;
          });
   }

   uint32_t NativeFunctions::kvGreaterEqual(uint32_t              handle,
                                            std::span<const char> key,
                                            uint32_t              matchKeySize)
   {
      INDEX_SERVICE_ENTERS(kvGreaterEqual);
      CallSplit::Host splitHost{1, CallSplit::sums.nSeek, CallSplit::sums.seek};
      return timeDb(  //
          *this,
          [&]
          {
             check(matchKeySize <= key.size(), "matchKeySize is larger than key");
             const auto& bucket = buckets[static_cast<KvHandle>(handle)];
             if (!bucket.isRead())
                abortMessage("Cannot read from this db handle " + bucket.to_string());
             checkHandleRead(*this, bucket);
             auto fullKey       = bucket.key(key);
             auto fullMatchSize = bucket.prefix.size() + matchKeySize;
             auto result =
                 bucket.trimResult(greaterEqualNotErased(*this, bucket.db, fullKey, fullMatchSize));
             auto bytes = key.size() + rowBytes(result);
             auto found = setResult(*this, result);
             chargeBytes(bytes);
             return found;
          });
   }

   uint32_t NativeFunctions::kvLessThan(uint32_t              handle,
                                        std::span<const char> key,
                                        uint32_t              matchKeySize)
   {
      INDEX_SERVICE_ENTERS(kvLessThan);
      return timeDb(  //
          *this,
          [&]
          {
             check(matchKeySize <= key.size(), "matchKeySize is larger than key");
             const auto& bucket = buckets[static_cast<KvHandle>(handle)];
             if (!bucket.isRead())
                abortMessage("Cannot read from this db handle " + bucket.to_string());
             checkHandleRead(*this, bucket);
             auto fullKey       = bucket.key(key);
             auto fullMatchSize = bucket.prefix.size() + matchKeySize;
             auto result        = bucket.trimResult(belowErased(
                 *this, bucket.db, database.kvLessThanRaw(bucket.db, fullKey, fullMatchSize),
                 fullMatchSize));
             auto bytes         = key.size() + rowBytes(result);
             auto found         = setResult(*this, result);
             chargeBytes(bytes);
             return found;
          });
   }

   uint32_t NativeFunctions::kvMax(uint32_t handle, std::span<const char> key)
   {
      INDEX_SERVICE_ENTERS(kvMax);
      return timeDb(  //
          *this,
          [&]
          {
             const auto& bucket = buckets[static_cast<KvHandle>(handle)];
             if (!bucket.isRead())
                abortMessage("Cannot read from this db handle " + bucket.to_string());
             checkHandleRead(*this, bucket);
             auto fullKey = bucket.key(key);
             auto result  = bucket.trimResult(belowErased(
                 *this, bucket.db, database.kvMaxRaw(bucket.db, fullKey), fullKey.size()));
             auto bytes   = key.size() + rowBytes(result);
             auto found   = setResult(*this, result);
             chargeBytes(bytes);
             return found;
          });
   }

   // What this execution has stored and freed so far
   // (doc/consensus/storage-billing.md)
   uint32_t NativeFunctions::kvGetStorageUsage()
   {
      INDEX_SERVICE_ENTERS(kvGetStorageUsage);
      check(code.flags & CodeRow::isPrivileged, "kvGetStorageUsage requires privileges");
      return setResult(*this, psio::to_pssz(transactionContext.storageUsage));
   }

   void NativeFunctions::checkoutSubjective()
   {
      INDEX_SERVICE_ENTERS(checkoutSubjective);
      database.checkoutSubjective();
   }
   bool NativeFunctions::commitSubjective()
   {
      INDEX_SERVICE_ENTERS(commitSubjective);
      return database.commitSubjective(*transactionContext.blockContext.systemContext.sockets,
                                       transactionContext.ownedSockets);
   }
   void NativeFunctions::abortSubjective()
   {
      INDEX_SERVICE_ENTERS(abortSubjective);
      database.abortSubjective();
   }

   int32_t NativeFunctions::socketOpen(std::span<const char> args)
   {
      INDEX_SERVICE_ENTERS(socketOpen);
      check(isSubjectiveContext(*this), "Sockets are only available during subjective execution");
      check(code.flags & CodeRow::isPrivileged, "Service is not allowed to open sockets");
      check(code.flags & ExecutionContext::isLocal, "Service is not allowed to open sockets");

      using Args = std::tuple<HttpRequest, std::optional<TLSInfo>, std::optional<SocketEndpoint>>;
      check(psio::validate_pssz<Args>(args).ok(), "Malformed arguments to socketOpen");

      if (auto* callbacks =
              transactionContext.blockContext.systemContext.sharedDatabase.getCallbacks())
      {
         if (callbacks->socketOpen)
         {
            std::int32_t result = -1;
            callbacks->socketOpen(args,
                                  [&](const std::shared_ptr<Socket>& socket)
                                  {
                                     check(result == -1, "socket already added");
                                     transactionContext.blockContext.systemContext.sockets->add(
                                         *transactionContext.blockContext.writer, socket,
                                         &transactionContext.ownedSockets);
                                     result = socket->id;
                                  });
            check(result != -1, "socketOpen failed to add a socket");
            return result;
         }
      }
      return -static_cast<std::int32_t>(wasi_errno_nosys);
   }

   int32_t NativeFunctions::socketSend(int32_t fd, std::span<const char> msg, std::uint32_t flags)
   {
      INDEX_SERVICE_ENTERS(socketSend);
      check(isSubjectiveContext(*this), "Sockets are only available during subjective execution");
      check(code.flags & CodeRow::isPrivileged, "Service is not allowed to write to socket");
      check(code.flags & ExecutionContext::isLocal, "Service is not allowed to write to socket");
      check(dbMode.sockets, "Sockets disabled during speculative execution");
      // The reply to an HTTP request says which block it was read at: the
      // head of this run, which is not the run that accepted the request
      // if the reply was deferred (gofractally/psibase#2357).
      HeadBlock head = [bc = &transactionContext.blockContext] { return bc->headStamp(); };
      return transactionContext.blockContext.systemContext.sockets->send(
          *transactionContext.blockContext.writer, fd, msg, flags, &head);
   }

   int32_t NativeFunctions::socketSetFlags(int32_t fd, std::uint32_t mask, std::uint32_t value)
   {
      INDEX_SERVICE_ENTERS(socketSetFlags);
      check(isSubjectiveContext(*this), "Sockets are only available during subjective execution");
      check(code.flags & CodeRow::isPrivileged, "Service is not allowed to write to socket");
      check(code.flags & ExecutionContext::isLocal, "Service is not allowed to write to socket");
      check(dbMode.sockets, "Sockets disabled during speculative execution");
      return database.socketSetFlags(fd, mask, value,
                                     *transactionContext.blockContext.systemContext.sockets,
                                     transactionContext.ownedSockets);
   }

   void NativeFunctions::emitEvent(std::uint32_t kind, std::span<const char> event)
   {
      INDEX_SERVICE_ENTERS(emitEvent);
      // Everything a service can observe here is the same on every node:
      // the event is not looked at, and whether it is kept is not visible.
      transactionContext.failIfAborting();
      check(kind < numEventKinds, "unknown kind of event");
      check(!dbMode.isSubjective && dbMode.isSync, "events can only be emitted by a transaction");
      // By size alone: no well-formed event is larger
      check(event.size() <= maxUiEventSize, "event too large");
      transactionContext.blockContext.emitEvent(code.codeNum, static_cast<EventKind>(kind), event,
                                                transactionContext.eventStart);
   }

   namespace
   {
      EventIndexer& indexerOf(NativeFunctions& self)
      {
         check(self.code.flags & CodeRow::isPrivileged, "Service is not allowed to index events");
         check(self.code.flags & ExecutionContext::isLocal,
               "Service is not allowed to index events");
         auto port = self.transactionContext.blockContext.systemContext.indexerPort;
         check(port != nullptr, "Events are indexed on the indexer's thread only");
         return *port;
      }
   }  // namespace

   uint32_t NativeFunctions::eventsRegion(std::span<char> region)
   {
      INDEX_SERVICE_ENTERS(eventsRegion);
      indexerOf(*this).registerRegion(region.data(), static_cast<std::uint32_t>(region.size()));
      return 0;
   }

   uint32_t NativeFunctions::eventsWait(std::span<char> region, uint32_t consumed)
   {
      INDEX_SERVICE_ENTERS(eventsWait);
      auto result = indexerOf(*this).waitEvents(region.data(), consumed);
      if (result == EventIndexer::finished)
         transactionContext.blockContext.indexerFinished = true;
      return static_cast<std::uint32_t>(result);
   }

   int32_t NativeFunctions::socketSubscribe(int32_t fd, std::span<const char> subscription)
   {
      INDEX_SERVICE_ENTERS(socketSubscribe);
      check(isSubjectiveContext(*this), "Sockets are only available during subjective execution");
      check(code.flags & CodeRow::isPrivileged, "Service is not allowed to subscribe a socket");
      check(code.flags & ExecutionContext::isLocal, "Service is not allowed to subscribe a socket");
      check(dbMode.sockets, "Sockets disabled during speculative execution");
      check(psio::validate_strict<UiSubscription>(psio::pssz{}, subscription).ok(),
            "Malformed arguments to socketSubscribe");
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

   std::uint32_t NativeFunctions::readFile(std::span<const char> filename)
   {
      INDEX_SERVICE_ENTERS(readFile);
      check(isSubjectiveContext(*this), "Files are only available during subjective execution");
      check(code.flags & CodeRow::isPrivileged, "Service is not allowed to read files");
      check(code.flags & ExecutionContext::isLocal, "Service is not allowed to read files");
      try
      {
         auto file = transactionContext.blockContext.systemContext.mountpoints->open(
             std::string_view{filename.data(), filename.size()});

         struct stat stat;
         if (::fstat(file.fd, &stat) < 0)
            return clearResult(*this);
         // -1 is reserved to indicate errors
         if (stat.st_size >= std::numeric_limits<std::uint32_t>::max())
            return clearResult(*this);
         std::vector<char> result(static_cast<std::size_t>(stat.st_size));
         char*             pos       = result.data();
         std::size_t       remaining = result.size();
         while (remaining)
         {
            auto count = ::read(file.fd, pos, remaining);
            if (count <= 0)
               return clearResult(*this);
            remaining -= count;
            pos += count;
         }
         return setResult(*this, std::move(result));
      }
      catch (std::system_error&)
      {
         return clearResult(*this);
      }
   }


   namespace
   {
      // The files of a node-local service. They are node state, not chain
      // state, so they exist only where subjective data does.
      FileStore& filesOf(NativeFunctions& self)
      {
         check(isSubjectiveContext(self), "Files are only available during subjective execution");
         check(self.code.flags & ExecutionContext::isLocal, "Service is not allowed to keep files");
         auto& files = self.transactionContext.blockContext.systemContext.files;
         check(!!files, "This node has no file store");
         return *files;
      }
      std::string_view text(std::span<const char> s)
      {
         return {s.data(), s.size()};
      }
   }  // namespace

   std::int32_t NativeFunctions::fileAppend(std::span<const char> name, std::span<const char> data)
   {
      INDEX_SERVICE_ENTERS(fileAppend);
      return filesOf(*this).append(code.codeNum, text(name), data) ? 0 : -1;
   }

   std::int32_t NativeFunctions::fileCommit(std::span<const char> pending,
                                            std::span<const char> name)
   {
      INDEX_SERVICE_ENTERS(fileCommit);
      return filesOf(*this).commit(code.codeNum, text(pending), text(name)) ? 0 : -1;
   }

   std::int32_t NativeFunctions::fileRemove(std::span<const char> name, std::uint32_t pending)
   {
      INDEX_SERVICE_ENTERS(fileRemove);
      return filesOf(*this).remove(code.codeNum, text(name), pending != 0) ? 0 : -1;
   }

   // The size as 8 bytes, little-endian, in the result buffer
   std::uint32_t NativeFunctions::fileSize(std::span<const char> name, std::uint32_t pending)
   {
      INDEX_SERVICE_ENTERS(fileSize);
      auto size = filesOf(*this).size(code.codeNum, text(name), pending != 0);
      if (!size)
         return clearResult(*this);
      std::vector<char> out(8);
      for (int i = 0; i < 8; ++i)
         out[i] = static_cast<char>(*size >> (8 * i));
      return setResult(*this, std::move(out));
   }

   std::uint32_t NativeFunctions::fileRead(std::span<const char> name,
                                           std::uint64_t         offset,
                                           std::uint32_t         length)
   {
      INDEX_SERVICE_ENTERS(fileRead);
      // What one call returns is bounded like any other value a service reads.
      constexpr std::uint32_t maxRead = 8 * 1024 * 1024;
      auto data = filesOf(*this).read(code.codeNum, text(name), offset, std::min(length, maxRead));
      if (!data)
         return clearResult(*this);
      return setResult(*this, std::move(*data));
   }

}  // namespace psibase
