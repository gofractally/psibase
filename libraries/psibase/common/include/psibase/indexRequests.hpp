#pragma once

// Index requests: the constants and the byte forms that are the same on every
// node (rust/node/psinode-native/INDEX-THREADS.md). The Rust node's twins are
// in rust/psibase/src/native_tables.rs and index_event.rs, and
// rust/node/psinode-native/src/index_threads.rs (the record) and db_mode.rs
// (the standard open). Both are held to
// rust/node/psinode-native/tests/data/index-bytes-vectors.txt and
// standard-open-vectors.txt.

#include <psibase/AccountNumber.hpp>
#include <psibase/MethodNumber.hpp>
#include <psibase/block.hpp>
#include <psibase/nativeTables.hpp>

#include <cstdint>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <tuple>
#include <vector>

namespace psibase
{
   /// Index threads 0 to 3. Thread 0 is the history index; its database is
   /// `writeOnly`. The database of thread n (1 to 3) is DbId 16 + n.
   inline constexpr std::uint32_t numIndexThreads = 4;
   /// The index requests a block may hold.
   inline constexpr std::uint32_t maxBlockIndexEvents = 65'535;
   /// The most bytes of an index request's key.
   inline constexpr std::size_t maxIndexKey = 64;
   /// The thread of the index services that cannot fail
   /// (CodeRow::indexCannotFail): only they are indexed there.
   inline constexpr std::uint32_t cannotFailIndexThread = 1;
   /// The most bytes of value of a request to that thread.
   inline constexpr std::uint32_t maxCannotFailEventValue = 1024;
   /// `flags` of indexEvent: the request is a tombstone and has no value.
   inline constexpr std::uint32_t indexTombstone = 1;

   /// The database of index thread `thread` (1 to 3).
   constexpr DbId eventsDb(std::uint32_t thread)
   {
      return static_cast<DbId>(static_cast<std::uint32_t>(DbId::events1) + thread - 1);
   }
   /// The index thread (1 to 3) whose database `db` is; none for any other
   /// database.
   constexpr std::optional<std::uint32_t> eventsThread(DbId db)
   {
      const auto first = static_cast<std::uint32_t>(DbId::events1);
      const auto n     = static_cast<std::uint32_t>(db);
      if (n >= first && n < first + numIndexThreads - 1)
         return n - first + 1;
      return std::nullopt;
   }

   /// One index request, as the block that holds it numbers it: what a
   /// transaction's indexEvent call made.
   struct IndexRequest
   {
      /// The request's number in its block, from 0.
      std::uint32_t eventNum = 0;
      /// The service that made it.
      AccountNumber emitter;
      /// The index service it is for.
      AccountNumber service;
      /// The gas it states: what its event may use. 0 on the thread of the
      /// services that cannot fail.
      std::uint64_t     gas = 0;
      std::vector<char> key;
      /// Absent for a tombstone.
      std::optional<std::vector<char>> value;
      friend bool operator==(const IndexRequest&, const IndexRequest&) = default;
   };

   /// What an indexEvent call must be whatever the block holds: the first
   /// of the two parts of the rule of which calls are refused (the second,
   /// which needs the block, is BlockContext::emitIndexEvent). The lengths
   /// are those of the call's arguments; the value's is held to its limit
   /// for a tombstone too. Why the call is refused; none if it is not. The
   /// Rust node's twin is index_threads::check_index_request; both are held
   /// to rust/node/psinode-native/tests/data/index-refusal-vectors.txt,
   /// where the set of refused calls is consensus and the texts are not.
   std::optional<std::string> indexRequestRefusal(std::uint32_t thread,
                                                  std::uint64_t gas,
                                                  std::uint32_t keyLen,
                                                  std::uint32_t valueLen,
                                                  std::uint32_t flags);

   /// What a host function costs an index service, in gas, and which host
   /// functions an index service may call at all
   /// (rust/node/psinode-native/INDEX-THREADS.md, "Host calls"; the Rust
   /// node's twin is src/index_gas.rs). The engine counts one gas for a
   /// call to a host function, whatever the host then does. So that an
   /// event's stated gas bounds its time, the node takes more: a fixed
   /// amount for the call and an amount for each byte the call reads or
   /// writes. The amounts decide which events fail: they are consensus,
   /// and they are all here. On the thread of the services that cannot
   /// fail nothing is counted, and the same functions are refused.
   namespace index_gas
   {
      /// For any host function an index service may call: what the call
      /// costs besides its bytes.
      inline constexpr std::uint64_t hostCall = 500;
      /// For a call that reads or writes the database (kvPut, kvRemove,
      /// kvGet, kvGreaterEqual, kvLessThan, kvMax): in place of hostCall.
      inline constexpr std::uint64_t databaseCall = 5'000;
      /// For each byte of a key or a value that a database call is given
      /// or finds, and for each byte any other call copies in or out.
      inline constexpr std::uint64_t hostByte = 1;
      /// For each byte sha256 is given, in place of hostByte.
      inline constexpr std::uint64_t sha256Byte = 20;

      /// What an index service's call of a host function is held to.
      struct Rule
      {
         /// The call fails, and with it the event.
         bool refused = true;
         /// Otherwise: this much gas, and its bytes.
         std::uint64_t gas = 0;
         friend bool   operator==(const Rule&, const Rule&) = default;
      };
      struct NamedRule
      {
         std::string_view name;
         Rule             rule;
      };
      inline constexpr Rule charged(std::uint64_t gas)
      {
         return {false, gas};
      }
      /// The rule for every host function, by the name a module imports
      /// it by.
      inline constexpr NamedRule rules[] = {
          // What the event was given, and what it leaves
          {"getCurrentAction", charged(hostCall)},
          {"getResult", charged(hostCall)},
          {"getKey", charged(hostCall)},
          {"setRetval", charged(hostCall)},
          {"writeConsole", charged(hostCall)},
          {"abortMessage", charged(0)},
          // Its own database: the standard database of a service, opened
          // as every service's library opens it (a call to db::open, which
          // the node answers itself, then importHandles). No other call is
          // answered.
          {"call", charged(hostCall)},
          {"importHandles", charged(hostCall)},
          {"kvOpenAt", charged(hostCall)},
          {"kvClose", charged(hostCall)},
          {"kvPut", charged(databaseCall)},
          {"kvRemove", charged(databaseCall)},
          {"kvGet", charged(databaseCall)},
          {"kvGreaterEqual", charged(databaseCall)},
          {"kvLessThan", charged(databaseCall)},
          {"kvMax", charged(databaseCall)},
          // The root, for a service that cannot fail (nothing is counted
          // there)
          {"indexSetRoot", charged(hostCall)},
          // A hash: sha256Byte for each byte of its input, not hostByte,
          // and nothing for the 32 bytes it writes
          {"sha256", charged(hostCall)},
          // Everything else: other services, the clock, chance, this
          // node's own limits and stores, the network, and the events a
          // transaction makes (no database by its number, whatever the
          // service's flags)
          {"kvOpen", {}},
          {"exportHandles", {}},
          {"kvGetStorageUsage", {}},
          {"clockTimeGet", {}},
          {"getRandom", {}},
          {"setMaxCpuTime", {}},
          {"checkoutSubjective", {}},
          {"commitSubjective", {}},
          {"abortSubjective", {}},
          {"socketOpen", {}},
          {"socketSend", {}},
          {"socketSetFlags", {}},
          {"socketSubscribe", {}},
          {"readFile", {}},
          {"fileAppend", {}},
          {"fileCommit", {}},
          {"fileRemove", {}},
          {"fileSize", {}},
          {"fileRead", {}},
          {"emitEvent", {}},
          {"indexEvent", {}},
          {"indexGasStated", {}},
          {"eventsRegion", {}},
          {"eventsWait", {}},
      };
      /// A name that is not in the list is refused.
      constexpr Rule rule(std::string_view name)
      {
         for (const auto& known : rules)
            if (known.name == name)
               return known.rule;
         return {};
      }
   }  // namespace index_gas

   /// What a chain sets for its index threads: one row of the native
   /// database, table indexConfigTable. Absent: the defaults below. Its form
   /// is fixed (16 bytes); a later setting gets a row of its own.
   struct IndexConfigRow
   {
      static constexpr std::uint32_t defaultCannotFailEventsPerTransaction = 7;
      static constexpr std::uint32_t defaultCannotFailEventsPerBlock       = 1000;

      /// The most index requests a transaction may make to the thread of
      /// the services that cannot fail.
      std::uint32_t maxCannotFailEventsPerTransaction = defaultCannotFailEventsPerTransaction;
      /// The most a block may make: at most maxBlockIndexEvents.
      std::uint32_t maxCannotFailEventsPerBlock = defaultCannotFailEventsPerBlock;
      /// The index service whose root is the header's eventMerkleRoot;
      /// account 0 for none.
      AccountNumber eventRootService = {};

      static constexpr auto db = psibase::DbId::native;
      auto                  key() const -> KeyPrefixType;
      friend bool operator==(const IndexConfigRow&, const IndexConfigRow&) = default;
      PSIO_REFLECT(IndexConfigRow,
                   definitionWillNotChange(),
                   maxCannotFailEventsPerTransaction,
                   maxCannotFailEventsPerBlock,
                   eventRootService)
   };
   auto indexConfigKey() -> KeyPrefixType;

   /// Why a write of the row with this key and value is refused; none if it
   /// is not. The check is the same whoever writes.
   std::optional<std::string> indexConfigRowRefusal(std::span<const char> key,
                                                    std::span<const char> value);

   /// Table 0 of an events database, under account 0: the index requests of
   /// a block that were not indexed, one row for each bit set in the
   /// block's record of failed events. Written and removed by the node only.
   inline constexpr NativeTableNum failedIndexEventTable = 0;
   /// A row is erased for a block whose time is more than this many
   /// microseconds after the time of the row's block.
   inline constexpr std::int64_t failedIndexEventLifetime = 3'600'000'000;
   /// The erased rows a block removes from one events database, besides
   /// failedIndexEventRemovalsPerFailure for each row the block added.
   inline constexpr std::uint64_t failedIndexEventRemovals           = 64;
   inline constexpr std::uint64_t failedIndexEventRemovalsPerFailure = 2;

   using FailedIndexEventPrefixType = std::tuple<AccountNumber, std::uint16_t, std::uint8_t>;
   using FailedIndexEventKeyType =
       std::tuple<AccountNumber, std::uint16_t, std::uint8_t, BlockNum, std::uint32_t>;
   auto failedIndexEventPrefix() -> FailedIndexEventPrefixType;
   auto failedIndexEventKey(BlockNum blockNum, std::uint32_t eventNum) -> FailedIndexEventKeyType;

   struct FailedIndexEventRow
   {
      BlockNum blockNum = 0;
      /// The time of the block: what the row's erasure is counted from.
      BlockTime     blockTime = {};
      std::uint32_t eventNum  = 0;
      /// The index service the request was for.
      AccountNumber service;
      /// The service that made the request.
      AccountNumber     emitter;
      std::vector<char> key;
      /// Absent for a tombstone.
      std::optional<std::vector<char>> value;
      /// The gas the request stated.
      std::uint64_t gas = 0;

      /// Whether the row is erased for a block of time `now`.
      bool isErased(BlockTime now) const
      {
         return (now - blockTime).count() > failedIndexEventLifetime;
      }
      // (`key` is the request's key; this is the row's)
      auto rowKey() const -> FailedIndexEventKeyType
      {
         return failedIndexEventKey(blockNum, eventNum);
      }
      friend bool operator==(const FailedIndexEventRow&, const FailedIndexEventRow&) = default;
      PSIO_REFLECT(FailedIndexEventRow,
                   blockNum,
                   blockTime,
                   eventNum,
                   service,
                   emitter,
                   key,
                   value,
                   gas)
   };

   /// The arguments of the action `index`, which the node gives an index
   /// service for a request (sender 0).
   struct IndexArgs
   {
      AccountNumber                    emitter;
      std::vector<char>                key;
      std::optional<std::vector<char>> value;
      std::uint32_t                    eventNum = 0;
      std::uint64_t                    gas      = 0;
      BlockNum                         blockNum = 0;
      BlockTime                        blockTime = {};
      PSIO_REFLECT(IndexArgs, emitter, key, value, eventNum, gas, blockNum, blockTime)
   };
   /// The arguments of the action `endBlock`, which the node gives the
   /// chain's root service at the end of every block (sender 0).
   struct EndBlockArgs
   {
      BlockNum  blockNum = 0;
      BlockTime blockTime = {};
      PSIO_REFLECT(EndBlockArgs, blockNum, blockTime)
   };
   inline constexpr MethodNumber indexMethod{"index"};
   inline constexpr MethodNumber endBlockMethod{"endBlock"};
   Action indexAction(AccountNumber service, const IndexArgs& args);
   Action endBlockAction(AccountNumber service, const EndBlockArgs& args);

   /// Zero-compresses 64-bit words with the packing of Cap'n Proto, in its
   /// one form: a run of zero words is as long as it can be (255 more at
   /// most), and after a word without a zero byte the count of words copied
   /// as they are is the number of following words that have no zero byte
   /// either (255 at most).
   std::vector<char> packWords(std::span<const std::uint64_t> words);
   /// Exactly `count` words; none if the bytes are not the packing of that
   /// many (too short, too long, or they describe more).
   std::optional<std::vector<std::uint64_t>> unpackWords(std::span<const char> data,
                                                         std::size_t           count);

   /// What a set bit of a record means: the record's first byte.
   inline constexpr std::uint8_t recordBitsAreFailed  = 0;
   inline constexpr std::uint8_t recordBitsAreIndexed = 1;

   /// A block's record of failed events: how many index requests the block
   /// made, and one bit a request, set for a failed one (bit n of word n / 64).
   struct IndexRecord
   {
      std::uint32_t              count = 0;
      std::vector<std::uint64_t> failed;
      friend bool operator==(const IndexRecord&, const IndexRecord&) = default;
   };
   /// The record as it is in a block, or none when no event failed (the
   /// block then has no record). One byte that says what a set bit means,
   /// the count in 16 bits little-endian, then one bit an event for exactly
   /// that many, as packed words. The meaning is the one that sets fewer
   /// bits (failed when equal), so a set of failures has one record.
   /// `failed` has a word for every 64 events and no bit set past `count`,
   /// which is 1 to maxBlockIndexEvents.
   std::optional<std::vector<char>> packIndexRecord(const IndexRecord& record);
   /// A record read from a block; none if it is not the one record of what
   /// it says ("the block's record of failed events is not valid").
   std::optional<IndexRecord> unpackIndexRecord(std::span<const char> record);

   /// The rule of db::open for the `service` database
   /// (packages/system/Db/src/Db.cpp), which the node applies itself on an
   /// index thread: to write (mode 2 or 3) the prefix begins with the
   /// caller's account as a key (8 bytes), to read only (mode 1) with the
   /// first 7 of those bytes. Why the open is refused; none if it is allowed.
   std::optional<std::string> standardOpenRefusal(AccountNumber         caller,
                                                  std::span<const char> prefix,
                                                  std::uint32_t         mode);
}  // namespace psibase
