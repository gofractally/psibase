#include <services/user/Explorer.hpp>
#include <services/system/Db.hpp>

#include <catch2/catch_test_macros.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <services/system/BlockLogRow.hpp>
#include <psio/to_hex.hpp>
#include <services/system/Producers.hpp>
#include <services/user/Events.hpp>
#include <services/user/EventsTables.hpp>
#include <services/user/Nop.hpp>

#include <algorithm>
#include <cctype>

using namespace psibase;
using namespace UserService;
using namespace SystemService;

// Explorer shows block headers and nothing of a block's body
// (gofractally/psibase#2446).

namespace
{
   std::string text(const std::vector<char>& bytes)
   {
      return std::string(bytes.begin(), bytes.end());
   }

   std::string hex(const Checksum256& value)
   {
      return psio::to_hex(
          std::span<const char>{reinterpret_cast<const char*>(value.data()), value.size()});
   }

   std::string lower(std::string s)
   {
      std::ranges::transform(s, s.begin(), [](unsigned char c) { return std::tolower(c); });
      return s;
   }

   // A row of the block log is a stored block (BlockLogRow.hpp),
   // not a block's PSSZ.
   bool hasBlock(TestChain& t, BlockNum num)
   {
      return !!t.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, num));
   }

   // What is read of a stored block here: its header. (Its parts may be
   // deflated, and nothing in this test inflates one.)
   struct StoredBlock
   {
      BlockHeader header;
   };
   StoredBlock storedBlock(TestChain& t, BlockNum num)
   {
      auto row = t.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, num));
      REQUIRE(!!row);
      auto read = SystemService::readStoredRow(*row);
      REQUIRE(read.has_value());
      return {psio::from_pssz<BlockHeader>(psio::trusted{read->header})};
   }

   BlockNum headNum(TestChain& t)
   {
      return t.kvGet<StatusRow>(StatusRow::db, statusKey()).value().head.value().header.blockNum;
   }
   // Asks `db` for a handle on the block log as `sender`, in a transaction
   auto openBlockLog(TestChain& t, AccountNumber sender, KvMode mode = KvMode::read)
   {
      Action act{.sender  = sender,
                 .service = Db::service,
                 .method  = MethodNumber{"open"},
                 .rawData = psio::to_pssz(std::tuple{DbId::blockLog, std::vector<char>{}, mode})};
      return TraceResult{t.pushTransaction(t.makeTransaction({std::move(act)}))};
   }
}  // namespace

struct HeaderReply
{
   Checksum256   previous;
   BlockNum      blockNum;
   BlockTime     time;
   AccountNumber producer;
   TermNum       term;
   BlockNum      commitNum;
   Checksum256   consensusState;
   Checksum256   trxHash;
   Checksum256   eventMerkleRoot;
   // The state delta of the block before, where the header names one (a
   // node's does; a tester chain makes no deltas and its headers name none)
   std::optional<StateDeltaRef> previousDelta;
   PSIO_REFLECT(HeaderReply,
                previous,
                blockNum,
                time,
                producer,
                term,
                commitNum,
                consensusState,
                trxHash,
                eventMerkleRoot,
                previousDelta)
};
struct BlockReply
{
   Checksum256   id;
   HeaderReply   header;
   std::uint32_t size;
   std::uint32_t headerSize;
   PSIO_REFLECT(BlockReply, id, header, size, headerSize)
};
struct ScannedReply
{
   BlockNum first;
   BlockNum last;
   bool     hasOlder;
   PSIO_REFLECT(ScannedReply, first, last, hasOlder)
};

constexpr std::string_view blockFields =
    "id header { previous blockNum time producer term commitNum consensusState trxHash "
    "eventMerkleRoot previousDelta { id size } } size headerSize";

// ---------------------------------------------------------------------------
// What was removed
// ---------------------------------------------------------------------------

TEST_CASE("nothing of a block's body is in the schema")
{
   DefaultTestChain t;

   auto reply = t.get(Explorer::service, "/graphql");
   REQUIRE(reply.status == HttpStatus::ok);
   auto schema = lower(text(reply.body));
   INFO(schema);

   // What the schema does have
   CHECK(schema.find("blocks(") != std::string::npos);
   CHECK(schema.find("eventmerkleroot") != std::string::npos);

   // No transaction, action, trace, signature or sender, by any name
   // (`trxHash` is a member of the header: a hash)
   for (std::string_view word : {"transaction", "action", "trace", "proof", "signature", "sender"})
   {
      INFO(word);
      CHECK(schema.find(word) == std::string::npos);
   }
}

TEST_CASE("queries for a block's body are refused")
{
   DefaultTestChain t;

   auto        alice = t.addAccount("alice");
   auto        bob   = t.addAccount("bob");
   std::string token = t.login(alice, Explorer::service);

   t.setAutoBlockStart(false);
   REQUIRE(t.from(alice).to<Nop>().nop().succeeded());
   REQUIRE(t.from(bob).to<Nop>().nop().succeeded());
   t.finishBlock();
   auto blockNum = headNum(t);

   // Any transaction id will do: the field is gone, found or not
   const std::string_view any = "any transaction";
   auto                   trxId = hex(sha256(any.data(), any.size()));

   const std::vector<std::string> removed = {
       // The transactions of a block
       "query { blocks(last: 1) { edges { node { transactions { id } } } } }",
       "query { blocks(last: 1) { edges { node { transactions { transaction { actions { sender "
       "service method rawData } } proofs } } } } }",
       std::format("query {{ block(blockNum: {}) {{ transactions {{ id numActions }} }} }}",
                   blockNum),
       // Counts taken from the body
       "query { blocks(last: 1) { edges { node { actionsReceived { service count } } } } }",
       // A transaction by its id
       std::format("query {{ transaction(id: \"{}\") {{ blockNum index }} }}", trxId),
       std::format("query {{ transaction(id: \"{}\", maxBlocks: 10) {{ transaction {{ id }} }} }}",
                   trxId),
   };

   for (const auto& query : removed)
   {
      // Signed out, and signed in as a party to one of the transactions
      for (bool signedIn : {false, true})
      {
         INFO(query << (signedIn ? " (alice)" : " (nobody)"));
         auto reply =
             signedIn
                 ? t.post<HttpReply>(Explorer::service, "/graphql", GraphQLBody{query}, token)
                 : t.post<HttpReply>(Explorer::service, "/graphql", GraphQLBody{query});
         auto body = text(reply.body);
         INFO(body);
         CHECK((reply.status != HttpStatus::ok || body.find("\"errors\"") != std::string::npos));
         // Nothing of the two transactions comes back
         CHECK(body.find("alice") == std::string::npos);
         CHECK(body.find("bob") == std::string::npos);
         CHECK(lower(body).find(lower(trxId)) == std::string::npos);
      }
   }
}

// ---------------------------------------------------------------------------
// What is shown
// ---------------------------------------------------------------------------

struct OneBlockData
{
   std::optional<HeaderReply> head;
   std::optional<BlockReply>  block;
   std::optional<BlockReply>  blockById;
   PSIO_REFLECT(OneBlockData, head, block, blockById)
};
struct OneBlockRoot
{
   OneBlockData data;
   PSIO_REFLECT(OneBlockRoot, data)
};

TEST_CASE("a block's header, id and sizes")
{
   DefaultTestChain t;

   auto alice = t.addAccount("alice");
   t.setAutoBlockStart(false);
   REQUIRE(t.from(alice).to<Nop>().nop().succeeded());
   t.finishBlock();

   auto blockNum = headNum(t);
   auto stored   = storedBlock(t, blockNum);
   auto id       = BlockInfo{stored.header}.blockId;

   auto query = std::format(
       "query {{ head {{ previous blockNum time producer term commitNum consensusState "
       "trxHash eventMerkleRoot }} block(blockNum: {0}) {{ {2} }} blockById(id: \"{1}\") {{ "
       "{2} }} }}",
       blockNum, hex(id), blockFields);
   auto reply = t.post<OneBlockRoot>(Explorer::service, "/graphql", GraphQLBody{query});

   REQUIRE(reply.data.head.has_value());
   CHECK(reply.data.head->blockNum == blockNum);

   REQUIRE(reply.data.block.has_value());
   const auto& block = *reply.data.block;
   CHECK(block.id == id);
   CHECK(block.header.previous == stored.header.previous);
   CHECK(block.header.blockNum == blockNum);
   CHECK(block.header.time == stored.header.time);
   CHECK(block.header.producer == stored.header.producer);
   CHECK(block.header.term == stored.header.term);
   CHECK(block.header.commitNum == stored.header.commitNum);
   CHECK(block.header.consensusState == stored.header.consensusState);
   CHECK(block.header.trxHash == stored.header.trxHash);
   CHECK(block.header.trxHash != Checksum256{});
   CHECK(block.header.previousDelta == stored.header.previousDelta);
   CHECK(block.header.eventMerkleRoot == stored.header.eventMerkleRoot);

   // The size of the row as stored, and the part of it that is the header
   auto row = t.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, blockNum));
   REQUIRE(!!row);
   CHECK(block.size == row->size());
   CHECK(block.headerSize == psio::to_pssz(stored.header).size());
   CHECK(block.headerSize < block.size);

   REQUIRE(reply.data.blockById.has_value());
   CHECK(reply.data.blockById->id == id);
   CHECK(reply.data.blockById->header.blockNum == blockNum);

   // A block that is not there, and an id that is no block's
   {
      auto missing = std::format(
          "query {{ block(blockNum: {}) {{ id }} blockById(id: \"{}\") {{ id }} }}", blockNum + 1000,
          std::string(64, '0'));
      auto none = t.post<OneBlockRoot>(Explorer::service, "/graphql", GraphQLBody{missing});
      CHECK(!none.data.block.has_value());
      CHECK(!none.data.blockById.has_value());
   }
   {
      // The right number in front, another hash behind it
      auto other = id;
      other[31] ^= 1;
      auto wrong = std::format("query {{ blockById(id: \"{}\") {{ id }} }}",
                               hex(other));
      auto none  = t.post<OneBlockRoot>(Explorer::service, "/graphql", GraphQLBody{wrong});
      CHECK(!none.data.blockById.has_value());
   }
}

struct PagedInfo
{
   bool        hasPreviousPage;
   bool        hasNextPage;
   std::string startCursor;
   std::string endCursor;
   PSIO_REFLECT(PagedInfo, hasPreviousPage, hasNextPage, startCursor, endCursor)
};
struct PagedHeader
{
   BlockNum blockNum;
   PSIO_REFLECT(PagedHeader, blockNum)
};
struct PagedNode
{
   PagedHeader   header;
   std::uint32_t size;
   PSIO_REFLECT(PagedNode, header, size)
};
struct PagedEdge
{
   PagedNode node;
   PSIO_REFLECT(PagedEdge, node)
};
struct PagedBlocks
{
   std::vector<PagedEdge> edges;
   PagedInfo              pageInfo;
   PSIO_REFLECT(PagedBlocks, edges, pageInfo)
};
struct PagedData
{
   PagedBlocks blocks;
   PSIO_REFLECT(PagedData, blocks)
};
struct PagedRoot
{
   PagedData data;
   PSIO_REFLECT(PagedRoot, data)
};

TEST_CASE("pages of large blocks are cut short")
{
   DefaultTestChain t;

   auto alice = t.addAccount("alice");

   constexpr std::size_t numBlocks   = 12;
   constexpr std::size_t payloadSize = 1024 * 1024;

   t.finishBlock();
   t.setAutoBlockStart(false);
   for (std::size_t i = 0; i < numBlocks; ++i)
   {
      Action act{.sender  = alice,
                 .service = Nop::service,
                 .method  = MethodNumber{"nop"},
                 .rawData = std::vector<char>(payloadSize, static_cast<char>(i))};
      REQUIRE(TraceResult{t.pushTransaction(t.makeTransaction({std::move(act)}))}.succeeded());
      t.finishBlock();
   }

   auto page = [&](std::string_view args)
   {
      std::string query = std::format(
          "query {{ blocks({}) {{ edges {{ node {{ header {{ blockNum }} size }} }} pageInfo {{ "
          "hasPreviousPage hasNextPage startCursor endCursor }} }} }}",
          args);
      return t.post<PagedRoot>(Explorer::service, "/graphql", GraphQLBody{query}).data.blocks;
   };

   // Each block holds over 1 MiB, so at most 5 fit in the default 6 MiB page
   auto newest = page(std::format("last: {}", numBlocks));
   REQUIRE(!newest.edges.empty());
   CHECK(newest.edges.size() <= 5);
   CHECK(newest.pageInfo.hasPreviousPage);
   // The size of a block is what is stored of it
   for (const auto& edge : newest.edges)
      CHECK(edge.node.size > payloadSize);

   BlockNum headNum  = newest.edges.back().node.header.blockNum;
   BlockNum firstNum = headNum - numBlocks + 1;

   std::vector<BlockNum> seen;
   for (auto p = newest;;)
   {
      for (auto it = p.edges.rbegin(); it != p.edges.rend(); ++it)
         seen.push_back(it->node.header.blockNum);
      if (seen.size() >= numBlocks)
         break;
      REQUIRE(p.pageInfo.hasPreviousPage);
      p = page(
          std::format("last: {}, before: \"{}\"", numBlocks - seen.size(), p.pageInfo.startCursor));
      REQUIRE(!p.edges.empty());
   }
   REQUIRE(seen.size() == numBlocks);
   for (std::size_t i = 0; i < seen.size(); ++i)
      CHECK(seen[i] == headNum - i);

   auto oldest = page(std::format("ge: {}, first: {}", firstNum, numBlocks));
   REQUIRE(!oldest.edges.empty());
   CHECK(oldest.edges.size() <= 5);
   CHECK(oldest.edges.front().node.header.blockNum == firstNum);
   CHECK(oldest.pageInfo.hasNextPage);

   // At least one block is returned even when it alone exceeds the limit
   t.startBlock();
   for (std::size_t i = 0; i < 7; ++i)
   {
      Action act{.sender  = alice,
                 .service = Nop::service,
                 .method  = MethodNumber{"nop"},
                 .rawData = std::vector<char>(payloadSize, static_cast<char>(i))};
      REQUIRE(TraceResult{t.pushTransaction(t.makeTransaction({std::move(act)}))}.succeeded());
   }
   t.finishBlock();
   auto huge = page(std::format("last: {}", numBlocks));
   REQUIRE(huge.edges.size() == 1);
   CHECK(huge.edges.front().node.header.blockNum == headNum + 1);
   CHECK(huge.edges.front().node.size > 7 * payloadSize);
   CHECK(huge.pageInfo.hasPreviousPage);
}

// ---------------------------------------------------------------------------
// Merkle events
// ---------------------------------------------------------------------------

struct EventRootReply
{
   BlockNum      blockNum;
   Checksum256   id;
   AccountNumber producer;
   Checksum256   eventMerkleRoot;
   PSIO_REFLECT(EventRootReply, blockNum, id, producer, eventMerkleRoot)
};
struct EventRootsReply
{
   std::vector<EventRootReply> blocks;
   ScannedReply                scanned;
   PSIO_REFLECT(EventRootsReply, blocks, scanned)
};
struct EventRootsData
{
   EventRootsReply           merkleEventBlocks;
   std::optional<BlockReply> block;
   bool                      merkleServiceInstalled;
   PSIO_REFLECT(EventRootsData, merkleEventBlocks, block, merkleServiceInstalled)
};
struct EventRootsRoot
{
   EventRootsData data;
   PSIO_REFLECT(EventRootsRoot, data)
};

// The merkle service, as a caller sees it: a service emits a merkle event
// with `emit` (thread 0; a key of its own; the event's bytes; the days its
// proof is kept).
struct MerkleService
{
   static constexpr auto service = AccountNumber{"merkle"};
   std::uint32_t         emit(std::uint8_t      thread,
                              std::vector<char> key,
                              std::vector<char> value,
                              std::uint16_t     days);
};
PSIO_REFLECT(MerkleService, method(emit, thread, key, value, days))

// What a merkle event is under its block's event root: who emitted it, its
// key and its bytes.
struct MerkleLeaf
{
   AccountNumber     emitter;
   std::vector<char> key;
   std::vector<char> value;
   PSIO_REFLECT(MerkleLeaf, emitter, key, value)
};

TEST_CASE("the event root of a block with merkle events")
{
   // A chain with the merkle service: an event is emitted through it.
   // (The default set has it already where a package of the set depends
   // on it; naming it makes this test's need plain.)
   auto packages = DefaultTestChain::defaultPackages();
   packages.push_back("Merkle");
   DefaultTestChain t{packages};

   auto alice = t.addAccount("alice");
   t.finishBlock();
   auto before = headNum(t);

   // Two merkle events in one block.
   t.setAutoBlockStart(false);
   t.startBlock();
   const std::vector<char> key{'r', 'e', 'l', 'a', 'y'};
   const std::vector<char> first{'o', 'n', 'e'};
   const std::vector<char> second{'t', 'w', 'o'};
   CHECK(t.from(alice).to<MerkleService>().emit(0, key, first, 1).returnVal() == 0);
   CHECK(t.from(alice).to<MerkleService>().emit(0, key, second, 1).returnVal() == 1);
   // The events service itself takes none from an ordinary account.
   CHECK(t.from(alice)
             .to<Events>()
             .event(EventDb::merkleEvent, MethodNumber{"relay"}, first)
             .failed("a merkle event is emitted with merkle.emit"));
   t.finishBlock();
   auto blockNum = headNum(t);
   REQUIRE(blockNum == before + 1);
   // ... and a block without any
   t.startBlock();
   t.finishBlock();

   // The root is over the block's merkle events, in order: each a leaf
   // of (who emitted it, its key, its bytes)
   Merkle merkle;
   merkle.push(MerkleLeaf{alice, key, first});
   merkle.push(MerkleLeaf{alice, key, second});
   auto expected = merkle.root();
   REQUIRE(expected != Checksum256{});

   auto query = std::format(
       "query {{ merkleEventBlocks(maxBlocks: 3) {{ blocks {{ blockNum id producer "
       "eventMerkleRoot }} scanned {{ first last hasOlder }} }} block(blockNum: {}) {{ {} }} "
       "merkleServiceInstalled }}",
       blockNum, blockFields);
   auto reply = t.post<EventRootsRoot>(Explorer::service, "/graphql", GraphQLBody{query});

   REQUIRE(reply.data.block.has_value());
   CHECK(reply.data.block->header.eventMerkleRoot == expected);
   // This chain has the `merkle` service, which answers for the events
   // and their proofs, and Explorer says so
   CHECK(reply.data.merkleServiceInstalled);

   const auto& found = reply.data.merkleEventBlocks;
   CHECK(found.scanned.last == blockNum + 1);
   CHECK(found.scanned.first == blockNum - 1);
   CHECK(found.scanned.hasOlder);
   REQUIRE(found.blocks.size() == 1);
   CHECK(found.blocks[0].blockNum == blockNum);
   CHECK(found.blocks[0].id == reply.data.block->id);
   CHECK(found.blocks[0].eventMerkleRoot == expected);
}

// ---------------------------------------------------------------------------
// Time gaps
// ---------------------------------------------------------------------------

struct TimeGapReply
{
   BlockNum      blockNum;
   AccountNumber producer;
   AccountNumber previousProducer;
   std::uint32_t gapMs;
   std::uint32_t missedBlocks;
   PSIO_REFLECT(TimeGapReply, blockNum, producer, previousProducer, gapMs, missedBlocks)
};
struct TimeGapsReply
{
   std::vector<TimeGapReply> gaps;
   std::uint32_t             total;
   std::uint32_t             usualIntervalMs;
   std::uint32_t             longestMs;
   ScannedReply              scanned;
   PSIO_REFLECT(TimeGapsReply, gaps, total, usualIntervalMs, longestMs, scanned)
};
struct TimeGapsData
{
   TimeGapsReply timeGaps;
   PSIO_REFLECT(TimeGapsData, timeGaps)
};
struct TimeGapsRoot
{
   TimeGapsData data;
   PSIO_REFLECT(TimeGapsRoot, data)
};

TEST_CASE("blocks that came late")
{
   DefaultTestChain t;
   t.setAutoBlockStart(false);

   // Blocks a second apart, then one four seconds after the block before it
   auto block = [&](TimePointSec time)
   {
      t.startBlock(time);
      t.finishBlock();
      return storedBlock(t, headNum(t)).header;
   };
   t.finishBlock();
   auto start = storedBlock(t, headNum(t)).header.time;
   for (int i = 1; i <= 5; ++i)
      block(start + Seconds{i});
   auto late = block(start + Seconds{9});
   for (int i = 10; i <= 12; ++i)
      block(start + Seconds{i});
   auto last = headNum(t);

   auto ask = [&](std::string_view args)
   {
      auto query = std::format(
          "query {{ timeGaps({}) {{ gaps {{ blockNum producer previousProducer gapMs "
          "missedBlocks }} total usualIntervalMs longestMs scanned {{ first last hasOlder }} }} }}",
          args);
      return t.post<TimeGapsRoot>(Explorer::service, "/graphql", GraphQLBody{query}).data.timeGaps;
   };

   // What the headers say of the last nine blocks: one of them came late
   struct Late
   {
      BlockNum      blockNum;
      std::uint32_t gapMs;
   };
   auto lateAmong = [&](BlockNum from, BlockNum to)
   {
      std::vector<Late> result;
      for (BlockNum num = to; num >= from; --num)
      {
         // (the difference of two block times in 64 signed bits)
         auto gap = (secondsOf(storedBlock(t, num).header.time) -
                     secondsOf(storedBlock(t, num - 1).header.time)) *
                    1000;
         if (gap >= 1500)
            result.push_back({num, static_cast<std::uint32_t>(gap)});
      }
      return result;
   };
   auto expected = lateAmong(last - 8, last);
   REQUIRE(expected.size() == 1);
   REQUIRE(expected[0].gapMs >= 3000);
   REQUIRE(expected[0].blockNum <= late.blockNum);

   auto recent = ask("maxBlocks: 9");
   CHECK(recent.scanned.last == last);
   CHECK(recent.scanned.first == last - 8);
   CHECK(recent.scanned.hasOlder);
   CHECK(recent.usualIntervalMs == 1000);
   CHECK(recent.longestMs == expected[0].gapMs);
   CHECK(recent.total == 1);
   REQUIRE(recent.gaps.size() == 1);
   CHECK(recent.gaps[0].blockNum == expected[0].blockNum);
   CHECK(recent.gaps[0].gapMs == expected[0].gapMs);
   CHECK(recent.gaps[0].missedBlocks == expected[0].gapMs / 1000 - 1);
   CHECK(recent.gaps[0].producer == late.producer);
   CHECK(recent.gaps[0].previousProducer == late.producer);

   // Only blocks before the late one: no gap among them
   auto older = ask(std::format("before: {}, maxBlocks: 3", expected[0].blockNum));
   CHECK(older.scanned.last == expected[0].blockNum - 1);
   CHECK(older.scanned.first == expected[0].blockNum - 3);
   CHECK(lateAmong(older.scanned.first, older.scanned.last).empty());
   CHECK(older.usualIntervalMs == 1000);
   CHECK(older.total == 0);
   CHECK(older.gaps.empty());
}

// ---------------------------------------------------------------------------
// Consensus changes
// ---------------------------------------------------------------------------

struct ProducerReply
{
   AccountNumber name;
   PSIO_REFLECT(ProducerReply, name)
};
struct ConsensusDataReply
{
   std::optional<std::vector<ProducerReply>> cft;
   std::optional<std::vector<ProducerReply>> bft;
   PSIO_REFLECT(ConsensusDataReply, cft, bft)
};
struct ConsensusReply
{
   ConsensusDataReply data;
   PSIO_REFLECT(ConsensusReply, data)
};
struct ConsensusChangeReply
{
   BlockNum                      blockNum;
   Checksum256                   id;
   TermNum                       term;
   BlockNum                      commitNum;
   std::string                   kind;
   std::optional<ConsensusReply> newConsensus;
   PSIO_REFLECT(ConsensusChangeReply, blockNum, id, term, commitNum, kind, newConsensus)
};
struct ConsensusChangesReply
{
   std::vector<ConsensusChangeReply> changes;
   ScannedReply                      scanned;
   PSIO_REFLECT(ConsensusChangesReply, changes, scanned)
};
struct ConsensusChangesData
{
   ConsensusChangesReply consensusChanges;
   PSIO_REFLECT(ConsensusChangesData, consensusChanges)
};
struct ConsensusChangesRoot
{
   ConsensusChangesData data;
   PSIO_REFLECT(ConsensusChangesRoot, data)
};

TEST_CASE("changes of consensus")
{
   DefaultTestChain t;

   auto dana  = t.addAccount("dana");
   auto elena = t.addAccount("elena");
   auto frank = t.addAccount("frank");
   auto gary  = t.addAccount("gary");
   t.startBlock();
   auto before = headNum(t);

   // A change of mode and of producers. The producers decide their own
   // set (gofractally/psibase#2484): the four register as candidates and
   // the one producer in force, which is enough alone, proposes the set.
   // (The helper finishes blocks until the set is in force.)
   t.setProducers({dana, elena, frank, gary}, true);
   t.startBlock();
   t.startBlock();
   t.startBlock();
   t.finishBlock();
   auto last = headNum(t);

   // What the headers say
   std::optional<BlockNum> announcedAt;
   std::optional<BlockNum> activatedAt;
   for (BlockNum num = before + 1; num <= last; ++num)
   {
      auto header   = storedBlock(t, num).header;
      auto previous = storedBlock(t, num - 1).header;
      if (header.newConsensus)
      {
         REQUIRE(!announcedAt);
         announcedAt = num;
      }
      else if (header.consensusState != previous.consensusState)
      {
         REQUIRE(!activatedAt);
         activatedAt = num;
      }
   }
   REQUIRE(!!announcedAt);

   constexpr std::string_view query =
       "query { consensusChanges { changes { blockNum id term commitNum kind newConsensus { data "
       "{ ... on CftConsensus { cft: producers { name } } ... on BftConsensus { bft: producers { "
       "name } } } } } scanned { first last hasOlder } } }";
   auto reply = t.post<ConsensusChangesRoot>(Explorer::service, "/graphql", GraphQLBody{query})
                    .data.consensusChanges;

   // The whole chain was looked at
   CHECK(reply.scanned.last == last);
   CHECK(!reply.scanned.hasOlder);
   CHECK(reply.scanned.first == storedBlock(t, reply.scanned.first).header.blockNum);
   CHECK(!hasBlock(t, reply.scanned.first - 1));

   // Newest first
   CHECK(std::ranges::is_sorted(reply.changes, std::greater{}, &ConsensusChangeReply::blockNum));

   auto find = [&](BlockNum num, std::string_view kind) -> const ConsensusChangeReply*
   {
      for (const auto& change : reply.changes)
         if (change.blockNum == num && change.kind == kind)
            return &change;
      return nullptr;
   };

   // The change made here
   auto announced = find(*announcedAt, "announced");
   REQUIRE(announced);
   CHECK(announced->id == BlockInfo{storedBlock(t, *announcedAt).header}.blockId);
   REQUIRE(announced->newConsensus.has_value());
   CHECK(!announced->newConsensus->data.cft.has_value());
   REQUIRE(announced->newConsensus->data.bft.has_value());
   {
      std::vector<AccountNumber> names;
      for (const auto& producer : *announced->newConsensus->data.bft)
         names.push_back(producer.name);
      CHECK(names == std::vector{dana, elena, frank, gary});
   }
   if (activatedAt)
   {
      CHECK(*activatedAt > *announcedAt);
      auto activated = find(*activatedAt, "activated");
      REQUIRE(activated);
      CHECK(!activated->newConsensus.has_value());
   }
   // Every change after `before` is one of the two
   for (const auto& change : reply.changes)
   {
      if (change.blockNum <= before || change.kind == "term")
         continue;
      CHECK((change.blockNum == *announcedAt || (activatedAt && change.blockNum == *activatedAt)));
   }

   // The chain's first block announces its first consensus
   auto genesis = find(reply.scanned.first, "announced");
   REQUIRE(genesis);
   REQUIRE(genesis->newConsensus.has_value());
}

// ---------------------------------------------------------------------------
// Explorer is a service like any other: it has no access to the block log
// ---------------------------------------------------------------------------

TEST_CASE("an old block's header, through a service with no access to the block log")
{
   DefaultTestChain t;
   for (int i = 0; i < 5; ++i)
   {
      t.startBlock();
   }
   t.finishBlock();

   // Rows of the block log are refused to Explorer as to anybody
   CHECK(openBlockLog(t, Explorer::service).failed("explorer cannot open db blockLog"));
   auto alice = t.addAccount("alice");
   CHECK(openBlockLog(t, alice).failed("alice cannot open db blockLog"));

   // ... and it answers for every block from the first, by its header
   auto last = headNum(t);
   BlockNum first = last;
   while (hasBlock(t, first - 1))
      --first;
   REQUIRE(first < last - 5);
   for (BlockNum num : {first, first + 1, last - 5, last})
   {
      INFO(num);
      auto stored = storedBlock(t, num);
      auto query  = std::format("query {{ block(blockNum: {}) {{ {} }} }}", num, blockFields);
      auto reply  = t.post<OneBlockRoot>(Explorer::service, "/graphql", GraphQLBody{query});
      REQUIRE(reply.data.block.has_value());
      CHECK(reply.data.block->id == BlockInfo{stored.header}.blockId);
      CHECK(reply.data.block->header.previous == stored.header.previous);
      CHECK(reply.data.block->header.time == stored.header.time);
      CHECK(reply.data.block->header.producer == stored.header.producer);
      CHECK(reply.data.block->headerSize == psio::to_pssz(stored.header).size());
   }

   // The whole log, oldest first
   auto page = t.post<PagedRoot>(
                    Explorer::service, "/graphql",
                    GraphQLBody{"query { blocks(first: 3) { edges { node { header { blockNum } "
                                "size } } pageInfo { hasPreviousPage hasNextPage startCursor "
                                "endCursor } } }"})
                   .data.blocks;
   // (the first blocks hold the chain's services: a page of them is cut
   // short by its size)
   REQUIRE(!page.edges.empty());
   for (std::size_t i = 0; i < page.edges.size(); ++i)
      CHECK(page.edges[i].node.header.blockNum == first + i);
   CHECK(!page.pageInfo.hasPreviousPage);
   CHECK(page.pageInfo.hasNextPage);
}

struct WalkNode
{
   Checksum256   id;
   PagedHeader   header;
   std::uint32_t size;
   std::uint32_t headerSize;
   PSIO_REFLECT(WalkNode, id, header, size, headerSize)
};
struct WalkEdge
{
   WalkNode node;
   PSIO_REFLECT(WalkEdge, node)
};
struct WalkBlocks
{
   std::vector<WalkEdge> edges;
   PagedInfo             pageInfo;
   PSIO_REFLECT(WalkBlocks, edges, pageInfo)
};
struct WalkData
{
   WalkBlocks            blocks;
   ConsensusChangesReply consensusChanges;
   TimeGapsReply         timeGaps;
   PSIO_REFLECT(WalkData, blocks, consensusChanges, timeGaps)
};
struct WalkRoot
{
   WalkData data;
   PSIO_REFLECT(WalkRoot, data)
};

struct PagedWalkData
{
   WalkBlocks blocks;
   PSIO_REFLECT(PagedWalkData, blocks)
};
struct PagedWalkRoot
{
   PagedWalkData data;
   PSIO_REFLECT(PagedWalkRoot, data)
};

// Every block of the chain in one query, where the blocks together are more
// than a service may hold: `db` hands out headers without taking rows into
// its memory. THE FAULT THIS CATCHES: a walk that reads the blocks themselves
// (or keeps what it read) runs out of the service's memory, and the query
// fails.
//
// The test stores that much ITSELF: blocks of one large action each, as many
// as it takes to pass the bound whatever else the chain holds. (It used to
// count on the boot blocks of the default packages being over the bound;
// they are a few megabytes either side of it from one week to the next.)
TEST_CASE("every block of the chain in one query")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice");

   // More than a service may hold
   constexpr std::uint64_t bound       = 32 * 1024 * 1024;
   constexpr std::size_t   payloadSize = 1024 * 1024;
   // Each block stores its action's data and more, so this many pass the bound
   constexpr std::size_t numBlocks = bound / payloadSize + 1;

   t.finishBlock();
   auto before = headNum(t);
   t.setAutoBlockStart(false);
   for (std::size_t i = 0; i < numBlocks; ++i)
   {
      Action act{.sender  = alice,
                 .service = Nop::service,
                 .method  = MethodNumber{"nop"},
                 .rawData = std::vector<char>(payloadSize, static_cast<char>(i))};
      REQUIRE(TraceResult{t.pushTransaction(t.makeTransaction({std::move(act)}))}.succeeded());
      t.finishBlock();
   }

   auto     last  = headNum(t);
   BlockNum first = last;
   while (hasBlock(t, first - 1))
      --first;
   // What THIS TEST stored, and nothing of what was there before it
   REQUIRE(last == before + numBlocks);
   std::uint64_t stored = 0;
   for (BlockNum num = before + 1; num <= last; ++num)
      stored += t.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, num)).value().size();
   REQUIRE(stored > bound);

   constexpr std::string_view query =
       "query { blocks(first: 1000) { edges { node { id header { blockNum } size headerSize } } "
       "pageInfo { hasPreviousPage hasNextPage startCursor endCursor } } consensusChanges(maxBlocks: "
       "50000) { changes { blockNum id term commitNum kind } scanned { first last hasOlder } } "
       "timeGaps(maxBlocks: 50000) { gaps { blockNum producer previousProducer gapMs missedBlocks } "
       "total usualIntervalMs longestMs scanned { first last hasOlder } } }";
   auto reply = t.post<WalkRoot>(Explorer::service, "/graphql", GraphQLBody{query}).data;

   // The two walks went through every block, by blockHeaders
   CHECK(reply.consensusChanges.scanned.first == first);
   CHECK(reply.consensusChanges.scanned.last == last);
   CHECK(!reply.consensusChanges.scanned.hasOlder);
   CHECK(reply.timeGaps.scanned.first == first);
   CHECK(reply.timeGaps.scanned.last == last);

   // The pages, by blockHeader: every block once, in order, each with its
   // id and its sizes
   auto     page = reply.blocks;
   BlockNum next = first;
   for (;;)
   {
      REQUIRE(!page.edges.empty());
      for (const auto& edge : page.edges)
      {
         INFO(next);
         REQUIRE(edge.node.header.blockNum == next);
         auto block = storedBlock(t, next);
         CHECK(edge.node.id == BlockInfo{block.header}.blockId);
         CHECK(edge.node.headerSize == psio::to_pssz(block.header).size());
         CHECK(edge.node.size ==
               t.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, next)).value().size());
         ++next;
      }
      if (!page.pageInfo.hasNextPage)
         break;
      auto more = std::format(
          "query {{ blocks(first: 1000, after: \"{}\") {{ edges {{ node {{ id header {{ blockNum "
          "}} size headerSize }} }} pageInfo {{ hasPreviousPage hasNextPage startCursor endCursor "
          "}} }} }}",
          page.pageInfo.endCursor);
      page = t.post<PagedWalkRoot>(Explorer::service, "/graphql", GraphQLBody{more}).data.blocks;
   }
   CHECK(next == last + 1);
}
