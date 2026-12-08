#include "services/user/Explorer.hpp"

#include <psibase/dispatch.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/serveGraphQL.hpp>
#include <psio/to_hex.hpp>
#include <services/system/HttpServer.hpp>
#include <services/user/ExplorerBlockLog.hpp>

#include <algorithm>
#include <chrono>
#include <cstring>
#include <functional>
#include <limits>
#include <map>

using namespace psibase;
using namespace SystemService;

// WHAT EXPLORER SHOWS (gofractally/psibase#2446)
//
// Somebody who does not run changed node software must not be able to see
// what other accounts do, and Explorer is a page that anybody can open. So
// it answers from block HEADERS, and from the stored size of a row, and from
// nothing else: no transaction, action, sender, signature or count taken
// from a block's body, for any viewer, signed in or not.
//
// Every read of the block log goes through `readRow`, and that takes a
// row's header from blockLogHeaderBytes (ExplorerBlockLog.hpp). Nothing in
// this file names a member of `Block` other than through that function.

namespace
{
   using BlockLog = TableIndex<Block, std::uint32_t>;
   using LogIterator = KvIterator<Block>;

   BlockLog blockLog()
   {
      return BlockLog{DbId::blockLog, {}, false};
   }

   // What Explorer has of one row of the block log
   struct LogRow
   {
      BlockHeader   header;
      std::uint32_t headerSize;  // bytes of the packed header
      std::uint32_t size;        // bytes of the row as it is stored
   };

   LogRow readRow(const LogIterator& it)
   {
      auto row   = it.view();
      auto bytes = blockLogHeaderBytes(row.bytes());
      return LogRow{.header     = psio::from_pssz<BlockHeader>(psio::trusted{bytes}),
                    .headerSize = static_cast<std::uint32_t>(bytes.size()),
                    .size       = it.valueSize()};
   }
}  // namespace

// A block as Explorer shows it: its header, its id (a hash of the header)
// and how large it is.
struct BlockQuery
{
   Checksum256 id;
   BlockHeader header;
   // The bytes of the block as this node stores it
   std::uint32_t size;
   // How many of them are the header
   std::uint32_t headerSize;
   PSIO_REFLECT(BlockQuery, id, header, size, headerSize)
};

static BlockQuery makeBlock(LogRow&& row)
{
   auto id = BlockInfo{row.header}.blockId;
   return BlockQuery{id, std::move(row.header), row.size, row.headerSize};
}

// The block log as PSIO's GraphQL engine pages through it
// (`psio::graphql::ordered_index`): the rows are headers.
struct HeaderLog
{
   using iterator = LogIterator;
   IndexView<Block, std::uint32_t> log;

   iterator begin() const { return log.begin(); }
   iterator end() const { return log.end(); }
   iterator lower_bound(std::span<const char> key) const { return log.lower_bound(key); }
   iterator upper_bound(std::span<const char> key) const { return log.upper_bound(key); }
   std::span<const char> key(const iterator& it) const { return log.key(it); }
   BlockQuery            row(const iterator& it) const { return makeBlock(readRow(it)); }
   std::size_t           row_bytes(const iterator& it) const { return it.valueSize(); }
};

// Default limit on the stored size of a page of blocks. A row is read whole
// to take its header, so a page is bounded by what is read, not by the
// number of rows asked for; it must fit in a query's 32 MiB of memory.
static constexpr std::uint32_t blocksPageBytes = 6 * 1024 * 1024;

// The Explorer UI keeps a window of 720 blocks and asks for
// `blocks(last: 720) { ... }`, which PSIO's engine counts above its default
// of 100 000 once a list inside a header is selected.
static constexpr psio::graphql::limits queryLimits{.max_complexity = 1'000'000};

// The queries that walk back through headers look at this many blocks unless
// told otherwise, and never at more than the cap.
static constexpr std::uint32_t scanDefaultBlocks = 5000;
static constexpr std::uint32_t scanMaxBlocks     = 50000;

// The blocks a walk looked at
struct ScannedRange
{
   // The oldest and the newest block looked at; both 0 if there was none
   BlockNum first = 0;
   BlockNum last  = 0;
   // Whether the block log has blocks before `first`: ask again with
   // `before: first` to go on
   bool hasOlder = false;
   PSIO_REFLECT(ScannedRange, first, last, hasOlder)
};

// Walks the headers of the block log from the newest block below `before`
// (from the head if there is none) towards the oldest, at most `maxBlocks`
// of them. `fn(header, previous)` is called for each, newest first;
// `previous` is the header of the block before it, or null for the oldest
// block the log holds.
template <typename F>
static ScannedRange scanHeaders(std::optional<BlockNum>      before,
                                std::optional<std::uint32_t> maxBlocks,
                                F&&                          fn)
{
   auto          index     = blockLog();
   auto          begin     = index.begin();
   auto          it        = before ? index.lower_bound(*before) : index.end();
   std::uint32_t remaining = std::min(maxBlocks.value_or(scanDefaultBlocks), scanMaxBlocks);

   ScannedRange               result;
   std::optional<BlockHeader> newer;
   while (it != begin && remaining-- > 0)
   {
      --it;
      auto header = readRow(it).header;
      if (newer)
         fn(*newer, &header);
      else
         result.last = header.blockNum;
      newer = std::move(header);
   }
   if (newer)
   {
      result.first = newer->blockNum;
      if (it != begin)
      {
         --it;
         auto header     = readRow(it).header;
         result.hasOlder = true;
         fn(*newer, &header);
      }
      else
      {
         fn(*newer, static_cast<const BlockHeader*>(nullptr));
      }
   }
   return result;
}

// One change of the chain's consensus, as the headers show it
struct ConsensusChange
{
   BlockNum      blockNum;
   Checksum256   id;
   BlockTime     time;
   AccountNumber producer;
   TermNum       term;
   BlockNum      commitNum;
   // - "announced": the header carries a new consensus (producers, mode,
   //   the services that verify signatures). From this block the old and
   //   the new consensus both have to agree.
   // - "activated": the announced consensus became the only one. This is
   //   the first block built after the announcing block was irreversible.
   // - "term": the term went up: producers chose a leader again.
   std::string kind;
   // The term of the block before, for "term"
   std::optional<TermNum> previousTerm;
   // The consensus announced, for "announced"
   std::optional<Consensus> newConsensus;
   // The hash of the consensus in force (current and announced) that the
   // header commits to
   Checksum256 consensusState;
   PSIO_REFLECT(ConsensusChange,
                blockNum,
                id,
                time,
                producer,
                term,
                commitNum,
                kind,
                previousTerm,
                newConsensus,
                consensusState)
};

struct ConsensusChanges
{
   // Newest first
   std::vector<ConsensusChange> changes;
   ScannedRange                 scanned;
   PSIO_REFLECT(ConsensusChanges, changes, scanned)
};

// A block that came later than blocks usually do
struct TimeGap
{
   BlockNum      blockNum;
   BlockTime     time;
   AccountNumber producer;
   // The block before it
   BlockTime     previousTime;
   AccountNumber previousProducer;
   // The time between the two, in milliseconds
   std::uint32_t gapMs;
   // How many blocks would have fit in between at the usual interval
   std::uint32_t missedBlocks;
   PSIO_REFLECT(TimeGap,
                blockNum,
                time,
                producer,
                previousTime,
                previousProducer,
                gapMs,
                missedBlocks)
};

struct TimeGaps
{
   // Newest first. At most `maxTimeGaps`; if there were more, the longest
   // are the ones kept.
   std::vector<TimeGap> gaps;
   // How many there were
   std::uint32_t total = 0;
   // The interval most blocks of the range came at, in milliseconds; 0 if
   // the range has fewer than two blocks
   std::uint32_t usualIntervalMs = 0;
   // The longest interval of the range, in milliseconds
   std::uint32_t longestMs = 0;
   ScannedRange  scanned;
   PSIO_REFLECT(TimeGaps, gaps, total, usualIntervalMs, longestMs, scanned)
};
static constexpr std::size_t maxTimeGaps = 500;

// A block during which merkle events were emitted: its header's event root
// is not zero.
struct EventRootBlock
{
   BlockNum      blockNum;
   Checksum256   id;
   BlockTime     time;
   AccountNumber producer;
   Checksum256   eventMerkleRoot;
   PSIO_REFLECT(EventRootBlock, blockNum, id, time, producer, eventMerkleRoot)
};

struct EventRootBlocks
{
   // Newest first
   std::vector<EventRootBlock> blocks;
   ScannedRange                scanned;
   PSIO_REFLECT(EventRootBlocks, blocks, scanned)
};

static std::optional<Checksum256> parseChecksum(const std::string& hex)
{
   std::vector<char> bytes;
   if (!psio::from_hex(hex, bytes) || bytes.size() != Checksum256{}.size())
      return std::nullopt;
   Checksum256 result;
   std::memcpy(result.data(), bytes.data(), result.size());
   return result;
}

static std::uint32_t toMs(MicroSeconds interval)
{
   auto ms = std::chrono::duration_cast<std::chrono::milliseconds>(interval).count();
   return static_cast<std::uint32_t>(
       std::clamp<std::int64_t>(ms, 0, std::numeric_limits<std::uint32_t>::max()));
}

struct Query
{
   /// A page may hold fewer blocks than requested, but never none if any match;
   /// use `pageInfo` to continue.
   auto blocks(psio::graphql::key_range<std::uint32_t> range, psio::graphql::page_args page) const
   {
      return psio::graphql::paginate(
          HeaderLog{IndexView{blockLog()}}, range, page,
          psio::graphql::page_budget{.max_bytes     = blocksPageBytes,
                                     .max_page_size = allRows.max_page_size});
   }

   std::optional<BlockQuery> block(std::uint32_t blockNum) const
   {
      auto index = blockLog();
      auto it    = index.lower_bound(blockNum);
      if (it == index.end())
         return std::nullopt;
      auto row = readRow(it);
      if (row.header.blockNum != blockNum)
         return std::nullopt;
      return makeBlock(std::move(row));
   }

   // A block's id starts with its number
   std::optional<BlockQuery> blockById(std::string id) const
   {
      auto target = parseChecksum(id);
      if (!target)
         return std::nullopt;
      std::uint32_t blockNum = 0;
      for (int i = 0; i < 4; ++i)
         blockNum = (blockNum << 8) | static_cast<std::uint8_t>((*target)[i]);
      auto result = block(blockNum);
      if (!result || result->id != *target)
         return std::nullopt;
      return result;
   }

   std::optional<BlockHeader> head() const
   {
      auto index = blockLog();
      auto it    = index.end();
      --it;
      if (it == index.end())
         return std::nullopt;
      return readRow(it).header;
   }

   // Changes of the producers and of the consensus mode, and changes of
   // term, among the `maxBlocks` blocks (default 5000, at most 50000) below
   // `before` (default: up to the head).
   ConsensusChanges consensusChanges(std::optional<std::uint32_t> before,
                                     std::optional<std::uint32_t> maxBlocks) const
   {
      ConsensusChanges result;
      result.scanned =
          scanHeaders(before, maxBlocks,
                      [&](const BlockHeader& header, const BlockHeader* previous)
                      {
                         auto add = [&](std::string kind)
                         {
                            result.changes.push_back(ConsensusChange{
                                .blockNum       = header.blockNum,
                                .id             = BlockInfo{header}.blockId,
                                .time           = header.time,
                                .producer       = header.producer,
                                .term           = header.term,
                                .commitNum      = header.commitNum,
                                .kind           = std::move(kind),
                                .consensusState = header.consensusState});
                            return &result.changes.back();
                         };
                         if (header.newConsensus)
                            add("announced")->newConsensus = header.newConsensus;
                         else if (previous && previous->consensusState != header.consensusState)
                            add("activated");
                         if (previous && previous->term != header.term)
                            add("term")->previousTerm = previous->term;
                      });
      return result;
   }

   // Blocks that came later than usual among the `maxBlocks` blocks (default
   // 5000, at most 50000) below `before` (default: up to the head). The
   // usual interval is the one most blocks of the range came at; a gap is
   // an interval at least one and a half times that.
   TimeGaps timeGaps(std::optional<std::uint32_t> before,
                     std::optional<std::uint32_t> maxBlocks) const
   {
      TimeGaps                               result;
      std::vector<TimeGap>                   intervals;
      std::map<std::uint32_t, std::uint32_t> counts;
      result.scanned = scanHeaders(
          before, maxBlocks,
          [&](const BlockHeader& header, const BlockHeader* previous)
          {
             if (!previous)
                return;
             auto ms = toMs(header.time - previous->time);
             ++counts[ms];
             result.longestMs = std::max(result.longestMs, ms);
             intervals.push_back(TimeGap{.blockNum         = header.blockNum,
                                         .time             = header.time,
                                         .producer         = header.producer,
                                         .previousTime     = previous->time,
                                         .previousProducer = previous->producer,
                                         .gapMs            = ms,
                                         .missedBlocks     = 0});
          });
      std::uint32_t most = 0;
      for (const auto& [ms, count] : counts)
      {
         if (count > most)
         {
            most                   = count;
            result.usualIntervalMs = ms;
         }
      }
      if (result.usualIntervalMs == 0)
         return result;
      const std::uint64_t usual = result.usualIntervalMs;
      for (auto& interval : intervals)
      {
         if (std::uint64_t{interval.gapMs} * 2 < usual * 3)
            continue;
         interval.missedBlocks =
             static_cast<std::uint32_t>((std::uint64_t{interval.gapMs} + usual / 2) / usual - 1);
         result.gaps.push_back(std::move(interval));
      }
      result.total = static_cast<std::uint32_t>(result.gaps.size());
      if (result.gaps.size() > maxTimeGaps)
      {
         std::ranges::stable_sort(result.gaps, std::greater{}, &TimeGap::gapMs);
         result.gaps.resize(maxTimeGaps);
         std::ranges::sort(result.gaps, std::greater{}, &TimeGap::blockNum);
      }
      return result;
   }

   // The blocks whose header has an event root that is not zero (blocks
   // during which merkle events were emitted) among the `maxBlocks` blocks
   // (default 5000, at most 50000) below `before` (default: up to the head).
   EventRootBlocks merkleEventBlocks(std::optional<std::uint32_t> before,
                                     std::optional<std::uint32_t> maxBlocks) const
   {
      EventRootBlocks result;
      result.scanned = scanHeaders(before, maxBlocks,
                                   [&](const BlockHeader& header, const BlockHeader*)
                                   {
                                      if (header.eventMerkleRoot == Checksum256{})
                                         return;
                                      result.blocks.push_back(
                                          EventRootBlock{.blockNum = header.blockNum,
                                                         .id       = BlockInfo{header}.blockId,
                                                         .time     = header.time,
                                                         .producer = header.producer,
                                                         .eventMerkleRoot =
                                                             header.eventMerkleRoot});
                                   });
      return result;
   }

   // Whether this chain has the `merkle` service: the service that keeps a
   // block's merkle events and their proofs, and answers for them. Without
   // it only the root in each header is known. (Absent is not the same as a
   // block that has no merkle events: that is a root of zero.)
   bool merkleServiceInstalled() const
   {
      return Native::tables(KvMode::read)
          .open<CodeTable>()
          .get(AccountNumber{"merkle"})
          .has_value();
   }
};
PSIO_REFLECT(  //
    Query,
    method(blocks, range, page),
    method(block, blockNum),
    method(blockById, id),
    method(head),
    method(consensusChanges, before, maxBlocks),
    method(timeGaps, before, maxBlocks),
    method(merkleEventBlocks, before, maxBlocks),
    method(merkleServiceInstalled))

namespace SystemService
{
   std::optional<psibase::HttpReply> Explorer::serveSys(psibase::HttpRequest   request,
                                                        std::optional<int32_t> socket,
                                                        std::optional<psibase::AccountNumber> user)
   {
      psibase::check(psibase::getSender() == HttpServer::service, "Wrong sender");
      if (auto result = psibase::serveGraphQL(request, Query{}, queryLimits))
         return result;
      return std::nullopt;
   }
}  // namespace SystemService

PSIBASE_DISPATCH(SystemService::Explorer)
