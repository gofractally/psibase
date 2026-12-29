// Joining by state deltas (doc/consensus/state-deltas.md, sections 5 and
// 12): the store's part (applyBlockDeltas), the stream as a node gives it
// (state_delta::serve) and the joiner (state_delta::Join), on chains of
// the test nodes. The twins of
// rust/node/psinode-native/tests/state_deltas.rs,
// a_node_joins_by_applying_the_deltas_and_then_runs_blocks, and of the
// five cases of rust/node/psinode/tests/delta_join.rs.
//
// The chains here are thin (the mock transact service writes no row of
// `service`): every block changes the status row and the rows of
// attesting, and the first block's delta holds the services. The one
// large row a test can have written is the code of a verify service
// (Chain::large): its block's delta is of several chunks, its header has
// the code as authCode, and the consensus changes with it.

#include <psibase/OpenSSLProver.hpp>
#include <psibase/cft.hpp>
#include <psibase/deltaProof.hpp>
#include <psibase/deltaProofVerify.hpp>
#include <psibase/deploymentTree.hpp>
#include <psibase/verifier.hpp>

#include <psibase/log.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>
#include <psibase/stateDelta.hpp>
#include <psibase/stateDeltaJoin.hpp>
#include <psibase/stateDeltaMerger.hpp>
#include <psibase/stateDeltaPrune.hpp>
#include <psibase/stateDeltaStream.hpp>
#include <psibase/stateDeltaSync.hpp>

#include <psibase/deltaJoin.hpp>
#include <websocket_delta_stream_session.hpp>

#include <boost/asio/io_context.hpp>
#include <boost/asio/local/stream_protocol.hpp>
#include <boost/beast/core/flat_buffer.hpp>
#include <boost/beast/http.hpp>
#include <boost/beast/http/vector_body.hpp>
#include <boost/beast/websocket.hpp>

#include <rapidjson/document.h>

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cstdlib>
#include <fstream>
#include <map>
#include <random>
#include <set>
#include <thread>

#include <catch2/catch_all.hpp>

#include "test_util.hpp"

using namespace psibase::net;
using namespace psibase;
using namespace psibase::test;
using namespace std::literals::chrono_literals;
namespace sd = psibase::state_delta;

namespace
{
   using cft_node = node<null_link, mock_routing, cft_consensus, ForkDb>;

   // A checkpoint every four blocks: 3, 7, 11, ...
   const sd::Parameters params{.fanOut = 4, .lowestLevel = 1, .rate = 100000000};

   sd::Bytes readBytes(const std::filesystem::path& path)
   {
      std::ifstream in{path, std::ios::binary};
      REQUIRE(in.good());
      return sd::Bytes{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
   }

   SharedDatabase sharedOf(TempDatabase& db)
   {
      auto           system = db.getSystemContext();
      SharedDatabase shared = system->sharedDatabase;
      db.sharedState->addSystemContext(std::move(system));
      return shared;
   }

   // Every row of `native` and `service` at `revision`: how many, and
   // their hash. (The events databases a delta covers too are the index
   // threads' and are not in this store's revisions.)
   struct State
   {
      std::size_t rows = 0;
      Checksum256 hash{};
      friend bool operator==(const State&, const State&) = default;
   };
   State stateOf(SharedDatabase shared, ConstRevisionPtr revision)
   {
      Database          database{shared, std::move(revision)};
      auto              reading = database.startRead();
      State             state;
      std::vector<char> all;
      auto              number = [&](std::uint64_t n)
      {
         for (int i = 0; i < 8; ++i)
            all.push_back(static_cast<char>(n >> (8 * i)));
      };
      for (auto db : {DbId::native, DbId::service})
      {
         std::vector<char> key;
         while (auto row = database.kvGreaterEqualRaw(db, key, 0))
         {
            number(static_cast<std::uint64_t>(db));
            number(row->key.size());
            all.insert(all.end(), row->key.begin(), row->key.end());
            number(row->value.size());
            all.insert(all.end(), row->value.begin(), row->value.end());
            key.assign(row->key.begin(), row->key.end());
            key.push_back(0);
            ++state.rows;
         }
      }
      state.hash = sha256(all.data(), all.size());
      return state;
   }

   // The head and the state of a store that no node has open
   std::pair<std::optional<std::pair<BlockNum, Checksum256>>, State> stored(TempDatabase& db)
   {
      auto                                            shared = sharedOf(db);
      std::optional<std::pair<BlockNum, Checksum256>> head;
      {
         Database database{shared, shared.getHead()};
         auto     reading = database.startRead();
         if (auto status = database.kvGet<StatusRow>(StatusRow::db, statusKey()))
            if (status->head)
               head.emplace(status->head->header.blockNum, status->head->blockId);
      }
      return {head, stateOf(shared, shared.getHead())};
   }

   // The merges a merge thread would make, made when the test says so:
   // every checkpoint at or below `head`, and every decided merge
   void mergeTo(sd::Merger& merger, BlockNum head, const sd::Merger::BlockDelta& blockDelta)
   {
      while (merger.schedule.nextCheckpoint() <= head)
      {
         merger.checkpoint(static_cast<std::uint32_t>(merger.schedule.nextCheckpoint()), blockDelta);
         while (merger.work(~std::size_t{0}))
         {
         }
      }
   }

   // The set's block at each checkpoint a node has done
   std::map<std::uint32_t, sd::Bytes> setsOf(const std::filesystem::path& deltas)
   {
      std::map<std::uint32_t, sd::Bytes> out;
      for (const auto& file : std::filesystem::directory_iterator{sd::setsDirectory(deltas)})
      {
         const auto name = file.path().filename().string();
         if (name.ends_with(".set"))
            out.emplace(static_cast<std::uint32_t>(std::stoul(name.substr(0, 8), nullptr, 16)),
                        readBytes(file.path()));
      }
      return out;
   }

   // The code of a real verify service with `more` bytes after it that no
   // engine reads (a custom section named "pad"): a module of over
   // `more` bytes, another one for every `seed`
   std::vector<char> largeModule(std::size_t more, std::uint32_t seed)
   {
      std::ifstream     in{"VerifyK1.wasm", std::ios::binary};
      std::vector<char> module{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
      REQUIRE(module.size() > 8);
      // section 0, its size (LEB128), the name, the bytes
      const std::string_view name = "\x03pad";
      module.push_back(0);
      for (auto size = name.size() + more;;)
      {
         const auto low = static_cast<char>(size & 0x7f);
         size >>= 7;
         if (size == 0)
         {
            module.push_back(low);
            break;
         }
         module.push_back(static_cast<char>(low | 0x80));
      }
      module.insert(module.end(), name.begin(), name.end());
      std::mt19937 rng{seed};
      for (std::size_t i = 0; i < more; ++i)
         module.push_back(static_cast<char>(rng()));
      return module;
   }

   // A producer with a chain, the state after each of its blocks, and
   // its merges
   struct Chain
   {
      boost::asio::io_context    ctx;
      NodeSet<cft_node>          nodes{ctx};
      std::optional<sd::Merger>  merger;
      std::map<BlockNum, State>  states;
      std::vector<AccountNumber> producers = makeAccounts({"a"});
      // The blocks that install a verify service whose code is over
      // `largeSize` bytes
      std::set<BlockNum>           large;
      static constexpr std::size_t largeSize = (2 << 20) + (300 << 10);
      // The blocks that install a verify service of ordinary size: a
      // change of the consensus with little in it
      std::set<BlockNum> changes;
      // The blocks whose state is within a change of the consensus
      std::set<BlockNum> within;

      // The producer's key, on a chain whose producer has one
      std::shared_ptr<OpenSSLProver> key;

      // `keyed`: the producer signs its blocks with a key, under a verify
      // service the chain has from its first block
      explicit Chain(BlockNum           last,
                     std::set<BlockNum> large   = {},
                     std::set<BlockNum> changes = {},
                     bool               keyed   = false)
          : large(std::move(large)), changes(std::move(changes))
      {
         if (keyed)
         {
            key         = std::make_shared<OpenSSLProver>(verifierFor(KeyType::secp256k1));
            auto prover = std::make_shared<CompoundProver>();
            prover->add(key);
            nodes.add(producers[0], prover);
            nodes[0].chain().stateDeltas = true;
            boot(nodes[0],
                 ConsensusData{CftConsensus{{Producer{producers[0], claimOf(key->key())}}}}, true);
         }
         else
         {
            nodes.add(producers);
            nodes[0].chain().stateDeltas = true;
            boot<CftConsensus>(nodes[0], producers);
         }
         extend(last);
      }
      ForkDb&               chain() { return nodes[0].chain(); }
      SharedDatabase        shared() { return nodes.nodes[0]->system->sharedDatabase; }
      std::filesystem::path deltas() { return sd::deltasDirectory(shared().directory()); }
      BlockNum              headNum() { return chain().get_head_state()->blockNum(); }
      Checksum256           id(BlockNum n) { return chain().get_block_id(n); }
      const State&          state(BlockNum n)
      {
         INFO("the state after block " << n << " was not seen");
         REQUIRE(states.contains(n));
         return states.at(n);
      }
      // The chain goes on to block `to` at least, a block a step
      void extend(BlockNum to)
      {
         while (headNum() < to)
         {
            // The producer opens the block after its head when that
            // block's second has come on its clock, not before (blocknet,
            // start_leader, blockAheadBound). The boot block is dated the
            // clock's own second, so for the one step after it no block
            // is open: what the next block is to hold goes into it at the
            // step after, when it is.
            const bool     open   = nodes.getBlockContext() != nullptr;
            const BlockNum before = headNum();
            if (open && large.contains(before + 1))
               install(before + 1);
            else if (open && changes.contains(before + 1))
               change(before + 1);
            runFor(ctx, 1s);
            // (a step without a block makes none, and opens one)
            if (!open)
            {
               REQUIRE(headNum() == before);
               REQUIRE(nodes.getBlockContext() != nullptr);
            }
            const auto head = chain().get_head_state();
            states.try_emplace(head->blockNum(), stateOf(shared(), head->revision));
            if (head->nextProducers)
               within.insert(head->blockNum());
         }
         merge();
      }
      // The block the producer is building, which is block `n`, makes a
      // large module a verify service
      void install(BlockNum n)
      {
         auto* block = nodes.getBlockContext();
         REQUIRE(block != nullptr);
         REQUIRE(block->current.header.blockNum == n);
         TempDir files{"psibase-large-module"};
         std::filesystem::create_directories(files.path);
         const auto file = files.path / "module.wasm";
         {
            const auto    module = largeModule(largeSize, n);
            std::ofstream out{file, std::ios::binary};
            out.write(module.data(), static_cast<std::streamsize>(module.size()));
            REQUIRE(out.good());
         }
         setVerify(block, "large-" + std::string(1, static_cast<char>('a' + n % 26)),
                   file.string());
      }
      // The block the producer is building, which is block `n`, makes
      // the K1 module a verify service under another name
      void change(BlockNum n)
      {
         auto* block = nodes.getBlockContext();
         REQUIRE(block != nullptr);
         REQUIRE(block->current.header.blockNum == n);
         setVerify(block, "verify-" + std::string(1, static_cast<char>('a' + n % 26)),
                   "VerifyK1.wasm");
      }
      void merge()
      {
         const auto directory = deltas();
         if (!merger)
            merger.emplace(params, sd::mergedDirectory(directory), sd::setsDirectory(directory),
                           sd::stateFile(directory));
         mergeTo(*merger, headNum(), [&](std::uint32_t number)
                 { return readBytes(sd::blockDeltaFile(directory, id(number))); });
      }
      std::map<std::uint32_t, sd::Bytes> sets() { return setsOf(deltas()); }
      // The id of the producer's set at `checkpoint`
      Checksum256 setId(std::uint32_t checkpoint)
      {
         const auto all = sets();
         REQUIRE(all.contains(checkpoint));
         return sha256(all.at(checkpoint).data(), all.at(checkpoint).size());
      }
      // The producer is told it has its set at `checkpoint`, as its merge
      // thread tells it, and the chain goes on until the block that
      // reveals the set has its proof of finality: the proof the node
      // then gives a joiner
      DeltaSetProof attest(std::uint32_t checkpoint)
      {
         nodes[0].delta_set_finished(checkpoint, setId(checkpoint));
         auto database = shared();
         for (int i = 0; i < 20; ++i)
         {
            if (auto proof = delta_proof::build(database);
                proof && proof->reveal.through == checkpoint)
               return *proof;
            extend(headNum() + 1);
         }
         FAIL("the set at block " << checkpoint << " was not attested and proven");
         return {};
      }
      // The node that was added last is stopped, as a process that ends:
      // nothing of it waits in the io_context when it is gone. Its store.
      TempDatabase stopLast()
      {
         REQUIRE(nodes.nodes.size() > 1);
         auto& node = nodes.nodes.back()->node;
         node.async_shutdown(false);
         node.consensus().cancel();
         node._record_timer.cancel();
         NodeSet<cft_node>::adjust_connection(node, nodes[0], false, {});
         NodeSet<cft_node>::adjust_connection(nodes[0], node, false, {});
         ctx.restart();
         ctx.poll();
         ctx.restart();
         TempDatabase db = nodes.nodes.back()->db;
         nodes.nodes.pop_back();
         return db;
      }
      // Every message the stream gives a joiner that sends `request`
      std::vector<sd::Bytes> serve(const sd::Request& request)
      {
         std::vector<sd::Bytes> frames;
         auto                   database = shared();
         sd::serve(database, deltas(), request,
                   [&](sd::Bytes frame)
                   {
                      frames.push_back(std::move(frame));
                      return true;
                   },
                   0ms);
         return frames;
      }
   };

   sd::JoinOptions options(const Checksum256& trusted, std::size_t batch)
   {
      return {.fromSet = true, .trustedHead = trusted, .batch = {batch, 8 << 20}};
   }

   // Feeds `frames` to `join` until it needs no more or `stopAfter` of
   // them were given. True: the join needs no more.
   bool feed(sd::Join&                     join,
             const std::vector<sd::Bytes>& frames,
             std::size_t                   stopAfter = ~std::size_t{0},
             std::vector<sd::Progress>*    events    = nullptr)
   {
      for (std::size_t i = 0; i < frames.size() && i < stopAfter; ++i)
         if (join.frame(frames[i], [&](const sd::Progress& event)
                        {
                           if (events)
                              events->push_back(event);
                        }))
            return true;
      return false;
   }

   // A whole join of `db` from `chain`, up to the block before `trusted`
   sd::Synced joinWhole(Chain&                     chain,
                        TempDatabase&              db,
                        BlockNum                   trusted,
                        std::size_t                batch,
                        std::vector<sd::Progress>* events = nullptr)
   {
      sd::Join   join{sharedOf(db), options(chain.id(trusted), batch)};
      const auto frames = chain.serve(join.request());
      // the join ends at the trusted block
      REQUIRE(feed(join, frames, ~std::size_t{0}, events));
      std::vector<std::string> notes;
      // (it ended as it should: finish removes the mark, and anything
      // that uses a Join leaves a database that opens)
      const bool marked = join.isMarked();
      const auto synced = join.finish(notes);
      CHECK((marked || synced.deltas == 0));
      CHECK(!join.isMarked());
      return synced;
   }

   // The error of a join that must refuse, which says `what`
   template <typename F>
   std::string refused(F&& f, std::string_view what)
   {
      try
      {
         f();
      }
      catch (sd::Fault& e)
      {
         INFO(e.what());
         CHECK(std::string_view{e.what()}.find(what) != std::string_view::npos);
         return e.what();
      }
      FAIL("not refused: " << what);
      return {};
   }

   // The joined store as a node: it runs the chain's blocks from `from`
   // on and has the chain's state, and merging on from the schedule it
   // has it makes the chain's set at every later checkpoint.
   void runsOn(Chain& chain, TempDatabase db, BlockNum from, BlockNum to)
   {
      chain.nodes.nodes.push_back(std::make_unique<TestNode<cft_node>>(
          chain.ctx, AccountNumber{"joiner"}, std::make_shared<CompoundProver>(), std::move(db),
          std::filesystem::path{}, [](cft_node& node) { node.chain().stateDeltas = true; }));
      auto& tested = *chain.nodes.nodes.back();
      auto& node   = tested.node;
      REQUIRE(node.chain().get_head_state()->blockId() == chain.id(from - 1));
      chain.nodes.connect_all();
      chain.extend(to);
      const auto head = chain.chain().get_head_state();
      REQUIRE(node.chain().get_head_state()->blockId() == head->blockId());
      CHECK(node.chain().get_head_state()->blockNum() >= from + 3);
      // (it ran the blocks: it has them)
      CHECK(node.chain().get_block_id(from) == chain.id(from));
      CHECK(stateOf(tested.system->sharedDatabase, node.chain().get_head_state()->revision) ==
            stateOf(chain.shared(), head->revision));
      // Its merges go on, over the blocks it ran and those it never ran
      // (their deltas are files it was given)
      const auto directory = sd::deltasDirectory(tested.system->sharedDatabase.directory());
      {
         sd::Merger merger{params, sd::mergedDirectory(directory), sd::setsDirectory(directory),
                           sd::stateFile(directory)};
         mergeTo(merger, head->blockNum(), [&](std::uint32_t number)
                 {
                    if (number >= from)
                       return readBytes(sd::blockDeltaFile(directory, chain.id(number)));
                    auto path = sd::blockDeltaByNumber(directory, number);
                    REQUIRE(path.has_value());
                    return readBytes(*path);
                 });
      }
      const auto  ours   = setsOf(directory);
      const auto  theirs = chain.sets();
      std::size_t later  = 0;
      for (const auto& [checkpoint, block] : ours)
      {
         INFO("the set at block " << checkpoint);
         REQUIRE(theirs.contains(checkpoint));
         CHECK(block == theirs.at(checkpoint));
         if (checkpoint >= from)
            ++later;
      }
      // the node made a set after it joined
      CHECK(later >= 1);
      // the merge state after the same checkpoints
      CHECK(readBytes(sd::stateFile(directory)) == readBytes(sd::stateFile(chain.deltas())));
      // (the node is stopped before its store goes, and the chain can go
      // on without it)
      chain.stopLast();
   }

   // The names of the files of `directory`, in order; none if it is not
   // there
   std::vector<std::string> filesOf(const std::filesystem::path& directory)
   {
      std::vector<std::string> names;
      std::error_code          ec;
      for (std::filesystem::directory_iterator file{directory, ec}, end; !ec && file != end;
           file.increment(ec))
         names.push_back(file->path().filename().string());
      std::ranges::sort(names);
      return names;
   }

   // A store that refused a set holds nothing of it: no directory block
   // and no kept schedule, no file of a delta, no merge state
   void holdsNothingOfASet(TempDatabase& db)
   {
      const auto deltas = sd::deltasDirectory(sharedOf(db).directory());
      CHECK(filesOf(sd::setsDirectory(deltas)) == std::vector<std::string>{});
      CHECK(filesOf(sd::mergedDirectory(deltas)) == std::vector<std::string>{});
      CHECK(!std::filesystem::exists(sd::stateFile(deltas)));
   }

   // The checkpoints of the sets a store would give a joiner that asks
   std::vector<std::uint32_t> keptSets(TempDatabase& db)
   {
      std::vector<std::uint32_t> checkpoints;
      for (const auto& [checkpoint, kept] : sd::prune::keptSchedules(
               sd::setsDirectory(sd::deltasDirectory(sharedOf(db).directory()))))
         checkpoints.push_back(checkpoint);
      return checkpoints;
   }

   std::size_t count(const std::vector<sd::Bytes>& frames, unsigned char kind)
   {
      return static_cast<std::size_t>(
          std::ranges::count_if(frames, [&](const sd::Bytes& frame) { return frame[0] == kind; }));
   }
   std::size_t position(const std::vector<sd::Bytes>& frames, unsigned char kind, std::size_t nth)
   {
      for (std::size_t i = 0; i < frames.size(); ++i)
         if (frames[i][0] == kind && nth-- == 0)
            return i;
      FAIL("no such message");
      return 0;
   }
}  // namespace

// Section 5: a store with no state is given, for each block but the last,
// the block's delta and the header of the block after it; then it is
// opened as a node and runs blocks.
TEST_CASE("delta join: a node joins by applying the deltas and then runs blocks",
          "[deltas][delta-join]")
{
   TEST_START(logger);
   Chain      chain{12};
   const auto last   = chain.headNum();
   const auto header = [&](BlockNum n)
   {
      auto block = chain.chain().get_block_by_num(n);
      REQUIRE(block);
      return (*block)->block().header().unpack();
   };
   const auto delta = [&](BlockNum n)
   { return readBytes(sd::blockDeltaFile(chain.deltas(), chain.id(n))); };

   TempDatabase db;
   {
      auto                     shared = sharedOf(db);
      auto                     writer = shared.createWriter();
      const auto               store  = sd::deltasDirectory(shared.directory());
      std::optional<BlockInfo> head;
      for (BlockNum n = 2; n < last; ++n)
      {
         INFO("block " << n);
         const auto bytes = delta(n);
         const auto next  = header(n + 1);
         // bytes that are not the ones the header names are refused, and
         // nothing is kept
         auto wrong = bytes;
         wrong[wrong.size() / 2] ^= 1;
         CHECK_THROWS_WITH(sd::applyBlockDelta(shared, writer, wrong, next, &store),
                           "state delta: these are not the bytes the header of the next block "
                           "names");
         // a delta that is not the next one is refused
         if (n + 2 <= last)
            CHECK_THROWS_AS(
                sd::applyBlockDelta(shared, writer, delta(n + 1), header(n + 2), &store),
                sd::Fault);
         const auto joined = sd::applyBlockDelta(shared, writer, bytes, next, &store);
         CHECK(joined.head.blockId == chain.id(n));
         CHECK(joined.applied.first == n);
         CHECK(joined.applied.last == n);
         // the state is the producer's at that block, row for row
         CHECK(stateOf(shared, shared.getHead()) == chain.state(n));
         // what names the delta of the head is in its entry, and the
         // delta is kept
         CHECK(shared.getDeltaRef(*writer, chain.id(n)) == next.previousDelta);
         CHECK_THAT(readBytes(sd::blockDeltaFile(store, chain.id(n))), sameBytesAs(bytes));
         // applied once: the same delta again is refused
         CHECK_THROWS_AS(sd::applyBlockDelta(shared, writer, bytes, next, &store), sd::Fault);
         head = joined.head;
      }
      REQUIRE(head.has_value());
      sd::finishJoin(shared, writer, *head);
      CHECK(stored(db).first == std::optional{std::pair{last - 1, chain.id(last - 1)}});
   }
   // It is opened as a node, and from here it runs blocks: the last one
   // the producer made, and those it makes from now on.
   runsOn(chain, std::move(db), last, last + 6);
}

// Several deltas in one call are one transaction of the store, but a
// delta that changes the consensus has one of its own; an error keeps
// what was published before it.
TEST_CASE("delta join: a group of deltas is applied whole", "[deltas][delta-join]")
{
   TEST_START(logger);
   Chain      chain{14};
   const auto last = chain.headNum();
   std::vector<sd::Bytes>   bytes;
   std::vector<BlockHeader> next;
   for (BlockNum n = 2; n < last; ++n)
   {
      bytes.push_back(readBytes(sd::blockDeltaFile(chain.deltas(), chain.id(n))));
      auto block = chain.chain().get_block_by_num(n + 1);
      REQUIRE(block);
      next.push_back((*block)->block().header().unpack());
   }
   auto group = [&](std::size_t from, std::size_t to)
   {
      std::vector<sd::DeltaWithNext> out;
      for (std::size_t i = from; i < to; ++i)
         out.push_back({bytes[i], &next[i]});
      return out;
   };
   TempDatabase db;
   auto         shared = sharedOf(db);
   auto         writer = shared.createWriter();
   CHECK_THROWS_WITH(sd::applyBlockDeltas(shared, writer, {}, nullptr),
                     "state delta: no delta to apply");
   // A delta whose status row is not a row a block writes is refused
   // before the row is written or read as one (the delta and the header
   // that names it may both be a peer's making): the row cut short,
   // bytes that are no row, and a row with a byte after it. The refusal
   // is the write check's, as of every row of `native` in a delta
   // (state_delta::apply).
   {
      const auto key = psio::encode(psio::key{}, statusKey());
      sd::Bytes  row;
      {
         Database   database{chain.shared(), chain.shared().getHead()};
         auto       reading = database.startRead();
         const auto raw     = database.kvGetRaw(StatusRow::db, key);
         REQUIRE(raw.has_value());
         row.assign(raw->begin(), raw->end());
      }
      auto cut = row;
      cut.resize(row.size() / 2);
      auto longer = row;
      longer.push_back(0);
      for (const auto& value : {cut, sd::Bytes(row.size(), 0xFF), longer})
      {
         const sd::Change put{.database = sd::dbNative,
                              .key      = sd::Bytes(key.begin(), key.end()),
                              .after    = value};
         const auto  made = sd::blockDelta(2, std::span{&put, 1});
         const auto  file = sd::fileId(made).ref;
         BlockHeader header;
         header.blockNum      = 3;
         header.previousDelta = StateDeltaRef{file.id, file.size};
         CHECK_THROWS_WITH(sd::applyBlockDelta(shared, writer, made, header, nullptr),
                           "state delta: native table 1: StatusRow has invalid format");
         CHECK(!stored(db).first.has_value());
         CHECK(stored(db).second.rows == 0);
      }
      // (the row itself, in such a delta, is read: it is refused for
      // what it says)
      const sd::Change put{.database = sd::dbNative,
                           .key      = sd::Bytes(key.begin(), key.end()),
                           .after    = row};
      const auto  made = sd::blockDelta(2, std::span{&put, 1});
      const auto  file = sd::fileId(made).ref;
      BlockHeader header;
      header.blockNum      = 3;
      header.previousDelta = StateDeltaRef{file.id, file.size};
      CHECK_THROWS_WITH(sd::applyBlockDelta(shared, writer, made, header, nullptr),
                        "state delta: the state is not the state of the delta's block");
      CHECK(stored(db).second.rows == 0);
      // A status row whose head has another id than the bytes of its
      // header give (P of doc/consensus/header-v2.md: the header's bytes
      // as they lie in the row that was applied, not the header packed
      // again) is refused, though the header that names the delta builds
      // on that id; with the id of those bytes the state is taken.
      StatusRow status;
      status.head.emplace();
      status.head->header.blockNum = 2;
      // (a state that has no row of the deployment tree has the tree of
      // no leaf, and its head's header names that root)
      status.head->header.deploymentRoot = deployment::noLeafRoot();
      status.head->blockId               = BlockInfo{status.head->header}.blockId;
      auto wrong                   = status;
      wrong.head->blockId[31] ^= 1;
      for (const auto* state : {&wrong, &status})
      {
         const auto       value = psio::to_pssz(*state);
         const sd::Change change{.database = sd::dbNative,
                                 .key      = sd::Bytes(key.begin(), key.end()),
                                 .after    = sd::Bytes(value.begin(), value.end())};
         const auto       delta = sd::blockDelta(2, std::span{&change, 1});
         const auto       named = sd::fileId(delta).ref;
         BlockHeader      after;
         after.blockNum       = 3;
         after.previous       = state->head->blockId;
         after.previousDelta  = StateDeltaRef{named.id, named.size};
         after.deploymentRoot = deployment::noLeafRoot();
         if (state == &wrong)
         {
            CHECK_THROWS_WITH(sd::applyBlockDelta(shared, writer, delta, after, nullptr),
                              "state delta: the state's head has another id than its header");
            CHECK(!stored(db).first.has_value());
            CHECK(stored(db).second.rows == 0);
         }
         else
         {
            TempDatabase other;
            auto         otherShared = sharedOf(other);
            auto         otherWriter = otherShared.createWriter();
            const auto   joined = sd::applyBlockDelta(otherShared, otherWriter, delta, after, nullptr);
            CHECK(joined.head.blockId == status.head->blockId);
            CHECK(stored(other).first == std::optional{std::pair{BlockNum{2}, status.head->blockId}});
         }
      }
   }
   // The first blocks of a chain change the consensus (the boot sets the
   // producers), so they are transactions of their own: a group that
   // fails at its sixth delta has published what came before it.
   auto spoiled = bytes;
   spoiled[5][spoiled[5].size() / 2] ^= 1;
   {
      std::vector<sd::DeltaWithNext> out;
      for (std::size_t i = 0; i < 8; ++i)
         out.push_back({spoiled[i], &next[i]});
      CHECK_THROWS_AS(sd::applyBlockDeltas(shared, writer, out, nullptr), sd::Fault);
   }
   const auto after = stored(db).first;
   // (nothing of the group that held the spoiled delta is kept: the head
   // is a block before it, and its state is that block's)
   if (after)
   {
      CHECK(after->first < 7);
      CHECK(after->second == chain.id(after->first));
      CHECK(stored(db).second == chain.state(after->first));
   }
   const std::size_t done   = after ? after->first - 1 : 0;
   const auto        joined = sd::applyBlockDeltas(shared, writer, group(done, bytes.size()), nullptr);
   CHECK(joined.head.blockId == chain.id(last - 1));
   CHECK(joined.applied.first == done + 2);
   CHECK(joined.applied.last == last - 1);
   CHECK(stored(db).second == chain.state(last - 1));
   // (no store was named: no delta was kept, and the head's delta is
   // named all the same)
   CHECK(!std::filesystem::exists(sd::deltasDirectory(shared.directory())));
   CHECK(shared.getDeltaRef(*writer, chain.id(last - 1)) == next.back().previousDelta);
}

// The deployment tree where state deltas make a state
// (doc/consensus/deployment-directory.md, 7.2): the head such a state
// names has the root of the tree in its header, the state's root row
// names that root (no row: the root of the tree of no leaf), and the
// header that names the delta has a root, as every header has. Each is
// asked before the state is published, of one delta and of a set, and a
// refusal leaves the store without a state. The twin of
// deployment_commitments_are_checked_before_publishing_deltas_and_sets in
// rust/node/psinode-native/tests/state_deltas.rs.
TEST_CASE("delta join: the deployment root is held before a delta or a set is published",
          "[deltas][delta-join][deployment-tree]")
{
   TEST_START(logger);
   TempDatabase db;
   auto         shared   = sharedOf(db);
   auto         writer   = shared.createWriter();
   const auto   statusAt = psio::encode(psio::key{}, statusKey());
   const auto   filled   = [](unsigned char byte)
   {
      Checksum256 result;
      result.fill(byte);
      return result;
   };
   using Root = std::optional<Checksum256>;
   struct Made
   {
      sd::Bytes   bytes;
      BlockHeader next;
   };
   // The delta of block 2 that leaves a state whose head is block 2, and
   // the header of block 3 that names it. `root` is the head's, `after`
   // the root of the header that names the delta, `row` the hash the
   // state's root row has.
   const auto make = [&](const Root& root, const Root& after, const Root& row)
   {
      BlockHeader header;
      header.blockNum       = 2;
      header.deploymentRoot = root;
      const BlockInfo head{header};
      Made            made;
      made.next.blockNum       = 3;
      made.next.previous       = head.blockId;
      made.next.deploymentRoot = after;
      StatusRow status;
      status.chainId                = head.blockId;
      status.current                = made.next;
      status.head                   = head;
      const auto              value = psio::to_pssz(status);
      std::vector<sd::Change> changes;
      changes.push_back({.database = sd::dbNative,
                         .key      = sd::Bytes(statusAt.begin(), statusAt.end()),
                         .after    = sd::Bytes(value.begin(), value.end())});
      if (row)
      {
         // The root row: one link, of no bit of an account, with the hash
         sd::Bytes link(9, 0);
         link.insert(link.end(), row->begin(), row->end());
         changes.push_back({.database = sd::dbNative,
                            .key   = sd::Bytes{0, static_cast<unsigned char>(deploymentTable), 0},
                            .after = std::move(link)});
      }
      made.bytes              = sd::blockDelta(2, std::span<const sd::Change>{changes});
      const auto file         = sd::fileId(made.bytes).ref;
      made.next.previousDelta = StateDeltaRef{file.id, file.size};
      return made;
   };
   const auto nothingKept = [&]
   {
      const auto kept = stored(db);
      CHECK(!kept.first.has_value());
      CHECK(kept.second.rows == 0);
   };
   // What a call says that must refuse
   const auto said = [](auto&& call) -> std::string
   {
      try
      {
         call();
      }
      catch (const sd::Fault& e)
      {
         return e.what();
      }
      return "taken";
   };
   const auto oneDelta = [&](const Made& made)
   { return said([&] { sd::applyBlockDelta(shared, writer, made.bytes, made.next, nullptr); }); };
   const auto aSet = [&](const Made& made)
   {
      const sd::View deltas[] = {made.bytes};
      return said([&] { sd::applySet(shared, writer, deltas, 2); });
   };
   const std::string disagrees = "deployment directory disagrees with head commitment";
   const std::string noRoot{deployment::noDeploymentRoot};

   // A head whose header names a root the state's tree does not have: no
   // root row, or the row of another root
   for (const auto& row : {Root{}, Root{filled(8)}})
   {
      INFO("a root row: " << row.has_value());
      const auto made = make(filled(7), filled(7), row);
      CHECK(oneDelta(made) == disagrees);
      nothingKept();
      CHECK(aSet(made) == disagrees);
      nothingKept();
   }
   // The root of the tree of no leaf is the root of a state without a
   // root row, and of no other: a row with that hash names no tree
   {
      const auto made =
          make(deployment::noLeafRoot(), deployment::noLeafRoot(), deployment::noLeafRoot());
      CHECK(oneDelta(made) == disagrees);
      nothingKept();
      CHECK(aSet(made) == disagrees);
      nothingKept();
   }
   // A head whose header has no root, with a tree in the state or
   // without: no state is taken under such a header, by a delta or a set.
   // The header that names the delta has a root here, so that it is the
   // head's own header that is refused.
   for (const auto& row : {Root{}, Root{filled(9)}})
   {
      INFO("a root row: " << row.has_value());
      const auto made = make(std::nullopt, deployment::noLeafRoot(), row);
      CHECK(oneDelta(made) == noRoot);
      nothingKept();
      CHECK(aSet(made) == noRoot);
      nothingKept();
   }
   // The header of the block after, which names the delta: the same
   // rule, for one delta and for a set that comes with its last delta
   auto made = make(deployment::noLeafRoot(), deployment::noLeafRoot(), std::nullopt);
   made.next.deploymentRoot.reset();
   CHECK(oneDelta(made) == noRoot);
   nothingKept();
   {
      const sd::View      deltas[] = {made.bytes};
      const sd::HeadDelta headDelta{.bytes = made.bytes, .nextHeader = &made.next};
      CHECK(said([&] { sd::applySetWithHeadDelta(shared, writer, deltas, 2, headDelta); }) ==
            noRoot);
      nothingKept();
   }
   // With a root, whichever it is, the header names the delta and the
   // state is taken
   made.next.deploymentRoot = filled(1);
   const auto joined        = sd::applyBlockDelta(shared, writer, made.bytes, made.next, nullptr);
   CHECK(joined.head.blockId == made.next.previous);
   CHECK(stored(db).first == std::optional{std::pair{BlockNum{2}, made.next.previous}});
}

TEST_CASE("delta join: a node joins from a set and the tail up to the trusted block and goes on",
          "[deltas][delta-join]")
{
   TEST_START(logger);
   Chain      chain{30};
   const auto sets = chain.sets();
   // the producer's sets came to have a base and deltas after it
   REQUIRE(sets.size() >= 6);
   const BlockNum trusted = 26;
   TempDatabase   db;
   {
      sd::Join join{sharedOf(db), options(chain.id(trusted), 3)};
      // an empty database asks for a set from before the trusted block
      CHECK(join.request() == sd::Request{1, std::nullopt, true, trusted});
      CHECK(join.request().toText() == "{\"after\":1,\"set\":true,\"before\":26}");
      CHECK(sd::Request::fromText(join.request().toText()) == join.request());
      CHECK(!join.head().has_value());
   }
   std::vector<sd::Progress> events;
   const auto                synced = joinWhole(chain, db, trusted, 3, &events);
   // the newest set below block 26 is the one at block 23 (the producer
   // is at block 30 and has newer ones)
   REQUIRE(synced.set.has_value());
   CHECK(synced.set->checkpoint == 23);
   CHECK(synced.set->id == sha256(sets.at(23).data(), sets.at(23).size()));
   CHECK(synced.set->deltas >= 2);
   INFO("the set: " << synced.set->deltas << " deltas, " << synced.set->bytes << " bytes");
   CHECK(synced.set->bytes > 1000);
   CHECK(synced.head == std::optional{std::pair{trusted - 1, chain.id(trusted - 1)}});
   // blocks 24 and 25 by their own deltas; block 23's was kept, not applied
   CHECK(synced.deltas == 2);
   REQUIRE(!events.empty());
   CHECK(events.front().kind == sd::Progress::set);
   CHECK(events.front().checkpoint == 23);
   CHECK(std::ranges::any_of(events, [](const sd::Progress& event)
                             { return event.kind == sd::Progress::setApplied && event.checkpoint == 23; }));
   CHECK(events.back().kind == sd::Progress::group);
   CHECK(events.back().checkpoint == 25);
   CHECK(events.back().deltas == 2);

   const auto [head, state] = stored(db);
   CHECK(head == std::optional{std::pair{trusted - 1, chain.id(trusted - 1)}});
   CHECK(state == chain.state(trusted - 1));
   // the schedule it was given is the producer's at that checkpoint, and
   // the set's block is kept
   const auto deltas = sd::deltasDirectory(sharedOf(db).directory());
   CHECK(readBytes(sd::scheduleFile(sd::setsDirectory(deltas), 23)) ==
         readBytes(sd::scheduleFile(sd::setsDirectory(chain.deltas()), 23)));
   CHECK(readBytes(sd::setsDirectory(deltas) / "00000017.set") == sets.at(23));
   // the delta of the set's own block was kept, and those of the tail
   for (BlockNum n = 23; n < trusted; ++n)
      CHECK(std::filesystem::exists(sd::blockDeltaFile(deltas, chain.id(n))));
   // a join that is run again has nothing to ask for but what follows its head
   {
      sd::Join join{sharedOf(db), options(chain.id(trusted), 3)};
      CHECK(join.request() == sd::Request{25, chain.id(25), false, std::nullopt});
      CHECK(sd::Request::fromText(join.request().toText()) == join.request());
   }
   // The node: it names the delta of its head (block 26 is held to it),
   // runs the blocks from the trusted one, and merges on.
   runsOn(chain, std::move(db), trusted, 40);
}

// The test stage `unmark` (PSINODE_TEST_DELTA_JOIN_PAUSE=unmark:MS) is
// inside finish: the join has ended at its block, and the mark of an
// unfinished join is still there until the pause is over. A test that
// stops a joiner there finds a database with its state and its mark.
// The twin of the Rust node's pause_for("unmark") in Join::finish.
TEST_CASE("delta join: at the test stage unmark the join has ended and its mark is still there",
          "[deltas][delta-join][join-pause]")
{
   TEST_START(logger);
   using clock = std::chrono::steady_clock;
   Chain          chain{30};
   const BlockNum trusted = 26;
   TempDatabase   db;
   const auto     root = sharedOf(db).root();
   sd::Join       join{sharedOf(db), options(chain.id(trusted), 3)};
   REQUIRE(feed(join, chain.serve(join.request())));
   REQUIRE(sd::joinIsUnfinished(root));
   // (another stage's pause is not this one's)
   {
      ::setenv("PSINODE_TEST_DELTA_JOIN_PAUSE", "tail:60000", 1);
      const auto at = clock::now();
      sd::pauseFor("unmark");
      CHECK(clock::now() - at < 10s);
   }
   ::setenv("PSINODE_TEST_DELTA_JOIN_PAUSE", "unmark:1000", 1);
   // What a watcher sees of the mark while finish runs: when, and
   // whether the mark was there
   std::atomic<bool>                             done{false};
   std::vector<std::pair<clock::duration, bool>> seen;
   const auto                                    start = clock::now();
   std::thread                                   watcher{[&]
                       {
                          while (!done)
                          {
                             const bool marked = sd::joinIsUnfinished(root);
                             seen.emplace_back(clock::now() - start, marked);
                             std::this_thread::sleep_for(5ms);
                          }
                       }};
   Logged                                        logged;
   std::vector<std::string>                      notes;
   const auto                                    synced = join.finish(notes);
   const auto                                    took   = clock::now() - start;
   done                                                 = true;
   watcher.join();
   ::unsetenv("PSINODE_TEST_DELTA_JOIN_PAUSE");
   CHECK(took >= 1000ms);
   CHECK(logged.count("Delta join: at unmark") == 1);
   // The join had ended: finish gives what it did
   CHECK(synced.head == std::optional{std::pair{trusted - 1, chain.id(trusted - 1)}});
   std::size_t during = 0;
   for (const auto& [at, marked] : seen)
      if (at >= 100ms && at <= 900ms)
      {
         ++during;
         CHECK(marked);
      }
   CHECK(during > 0);
   // And after it the mark is gone
   CHECK(!sd::joinIsUnfinished(root));
   CHECK(!join.isMarked());
   CHECK(stored(db).first == std::optional{std::pair{trusted - 1, chain.id(trusted - 1)}});
}

TEST_CASE("delta join: a join stopped after any message is taken up and ends the same",
          "[deltas][delta-join]")
{
   TEST_START(logger);
   Chain          chain{30};
   const BlockNum head = chain.headNum();
   // (the join ends one block below the trusted one; the stream gives the
   // header of a block only when the block after it is there)
   const BlockNum trusted = 30;
   REQUIRE(head >= trusted);
   const auto whole = chain.serve(sd::Request{1, std::nullopt, true, trusted});
   // the set at block 27: its block, chunks of two deltas or more, then
   // block deltas
   REQUIRE(whole.size() >= 6);
   CHECK(whole[0][0] == sd::frameSet);
   const auto chunks = count(whole, sd::frameChunk);
   INFO(chunks << " chunks");
   CHECK(chunks >= 2);
   CHECK(count(whole, sd::frameDelta) >= 3);
   std::map<std::string, int> stoppedIn;
   for (std::size_t stop = 0; stop < whole.size(); ++stop)
   {
      INFO("stopped after " << stop << " messages");
      TempDatabase db;
      {
         sd::Join   join{sharedOf(db), options(chain.id(trusted), 1)};
         const bool done = feed(join, whole, stop);
         CHECK((!done || stop + 1 >= whole.size() || stop >= position(whole, sd::frameDelta, 2) + 1));
         // (destroyed here: the join is not finished, as a process that ends)
      }
      const auto [before, state] = stored(db);
      // The mark of a join that did not finish is there from before the
      // first thing was applied, and a join that stops does not remove
      // it: a database with a state the join made has it, however far
      // the join came (to its last block too: who runs it removes it).
      const auto root = sharedOf(db).root();
      CHECK(sd::joinIsUnfinished(root) == before.has_value());
      if (!before)
      {
         // nothing of a set is applied before all of it and the delta of
         // its last block
         CHECK(state.rows == 0);
         ++stoppedIn["the set"];
      }
      else
      {
         CHECK(before->second == chain.id(before->first));
         CHECK(state == chain.state(before->first));
         ++stoppedIn[before->first == 27 ? "after the set" : "the tail"];
      }
      // taken up: what follows the head, and nothing twice (a delta that
      // is not of the block after the head is refused by the store)
      const auto synced = joinWhole(chain, db, trusted, 1);
      CHECK(synced.head == std::optional{std::pair{trusted - 1, chain.id(trusted - 1)}});
      CHECK(synced.set.has_value() == !before.has_value());
      const auto [after, joined] = stored(db);
      CHECK(after == std::optional{std::pair{trusted - 1, chain.id(trusted - 1)}});
      CHECK(joined == chain.state(trusted - 1));
      CHECK(!sd::joinIsUnfinished(root));
   }
   CHECK(stoppedIn["the set"] >= 3);
   CHECK(stoppedIn.contains("after the set"));
   CHECK(stoppedIn.contains("the tail"));
   // One of them goes on as a node: stopped inside the tail.
   TempDatabase db;
   {
      sd::Join join{sharedOf(db), options(chain.id(trusted), 1)};
      feed(join, whole, position(whole, sd::frameDelta, 1) + 1);
   }
   CHECK(stored(db).first == std::optional{std::pair{BlockNum{28}, chain.id(28)}});
   joinWhole(chain, db, trusted, 1);
   runsOn(chain, std::move(db), trusted, 38);
}

TEST_CASE("delta join: a wrong trusted block is refused", "[deltas][delta-join]")
{
   TEST_START(logger);
   Chain chain{30};
   // A block of the trusted block's number that is another block: the
   // stream's header of that number is refused, and the delta it came
   // with (of the block before) is not applied.
   {
      auto other = chain.id(26);
      other[20] ^= 1;
      TempDatabase db;
      {
         sd::Join   join{sharedOf(db), options(other, 1)};
         const auto frames = chain.serve(join.request());
         const auto error  = refused([&] { feed(join, frames); }, "not the trusted block");
         CHECK(error.find("is the peer's word") != std::string::npos);
      }
      const auto [head, state] = stored(db);
      // (the set at block 23 and the delta of block 24 came before the
      // header of block 26)
      CHECK(head == std::optional{std::pair{BlockNum{24}, chain.id(24)}});
      CHECK(state == chain.state(24));
   }
   // The set's own last block is followed by the wrong block: nothing is
   // applied.
   {
      auto other = chain.id(24);
      other[20] ^= 1;
      TempDatabase db;
      {
         sd::Join   join{sharedOf(db), options(other, 1)};
         const auto frames = chain.serve(join.request());
         refused([&] { feed(join, frames); }, "not the trusted block");
      }
      CHECK(!stored(db).first.has_value());
   }
   // A trusted block the peer's chain does not reach: the stream ends
   // first.
   {
      auto           beyond = chain.id(30);
      const BlockNum number = chain.headNum() + 10;
      for (int i = 0; i < 4; ++i)
         beyond[i] = static_cast<std::uint8_t>(number >> (24 - 8 * i));
      TempDatabase db;
      sd::Join     join{sharedOf(db), options(beyond, 64)};
      const auto   frames = chain.serve(join.request());
      CHECK(feed(join, frames));
      std::vector<std::string> notes;
      refused([&] { join.finish(notes); }, "did not reach the trusted block");
      // (what it applied is not tied to a block the operator trusts: the
      // mark stays)
      CHECK(sd::joinIsUnfinished(sharedOf(db).root()));
   }
   // A set that is not from before the trusted block (a peer that does
   // not heed `before`) is refused before a chunk of it is taken.
   {
      TempDatabase db;
      {
         sd::Join   join{sharedOf(db), options(chain.id(22), 64)};
         const auto frames = chain.serve(sd::Request{1, std::nullopt, true, std::nullopt});
         refused([&] { feed(join, frames); }, "not below the trusted block");
      }
      CHECK(!stored(db).first.has_value());
   }
}

TEST_CASE("delta join: a corrupted message is refused and nothing after the last good delta "
          "is applied",
          "[deltas][delta-join]")
{
   TEST_START(logger);
   Chain          chain{30};
   const BlockNum trusted = 30;
   const auto     whole   = chain.serve(sd::Request{1, std::nullopt, true, trusted});
   auto           spoiled = [&](std::size_t at, std::size_t offsetFromEnd)
   {
      auto frames = whole;
      REQUIRE(frames[at].size() > offsetFromEnd + 9);
      frames[at][frames[at].size() - offsetFromEnd] ^= 0x40;
      return frames;
   };
   auto run = [&](TempDatabase& db, const std::vector<sd::Bytes>& frames, std::string_view what)
   {
      sd::Join join{sharedOf(db), options(chain.id(trusted), 1)};
      refused([&] { feed(join, frames); }, what);
   };
   // a byte of the set's block
   {
      auto frames = whole;
      frames[0][45] ^= 1;
      TempDatabase db;
      run(db, frames, "not the one its id names");
      CHECK(!stored(db).first.has_value());
   }
   // a byte of the first chunk of the set (of its base), and of the last
   TempDatabase base;
   run(base, spoiled(position(whole, sd::frameChunk, 0), 100), "is not the one the set names");
   CHECK(!stored(base).first.has_value());
   {
      const auto   lastChunk = position(whole, sd::frameDelta, 0) - 1;
      TempDatabase db;
      run(db, spoiled(lastChunk, 3), "is not the one the set names");
      CHECK(!stored(db).first.has_value());
      // (the file that failed is not left under the name of a delta)
      const auto merged = sd::mergedDirectory(sd::deltasDirectory(sharedOf(db).directory()));
      for (const auto& file : std::filesystem::directory_iterator{merged})
         CHECK(file.path().extension() == ".delta");
   }
   // a chunk that is not the next one
   {
      auto frames = whole;
      std::swap(frames[1], frames[2]);
      TempDatabase db;
      run(db, frames, "not the next piece of the delta");
      CHECK(!stored(db).first.has_value());
   }
   // a byte of the delta of the set's last block: the set is not applied
   {
      TempDatabase db;
      run(db, spoiled(position(whole, sd::frameDelta, 0), 5),
          "not the one the header of the next block names");
      CHECK(!stored(db).first.has_value());
   }
   // a header that is not exactly its packing (a byte after its end is
   // counted to it): refused, as bytes that are hashed must be
   {
      auto        frames = whole;
      auto&       frame  = frames[position(whole, sd::frameDelta, 1)];
      const auto  length = static_cast<std::size_t>(frame[45]) | (std::size_t{frame[46]} << 8);
      const auto  at     = 49 + length;
      const auto  more   = static_cast<std::uint32_t>(length + 1);
      frame.insert(frame.begin() + static_cast<std::ptrdiff_t>(at), 0);
      for (int i = 0; i < 4; ++i)
         frame[45 + i] = static_cast<unsigned char>(more >> (8 * i));
      TempDatabase db;
      run(db, frames, "the header of block 29");
      // (the set and the delta of its last block came before it)
      CHECK(stored(db).first == std::optional{std::pair{BlockNum{27}, chain.id(27)}});
   }
   // a byte of a block delta of the tail: the database stays at the block
   // before it
   const auto   bad = position(whole, sd::frameDelta, 2);
   TempDatabase tail;
   run(tail, spoiled(bad, 5), "not the bytes the header of the next block names");
   {
      const auto [head, state] = stored(tail);
      CHECK(head == std::optional{std::pair{BlockNum{28}, chain.id(28)}});
      CHECK(state == chain.state(28));
   }
   // the peer ends the stream with an error: what came before it stays
   TempDatabase peerError;
   {
      std::vector<sd::Bytes> frames(whole.begin(), whole.begin() + static_cast<std::ptrdiff_t>(bad));
      const std::string_view reason = "this node does not have the state delta of block 29";
      sd::Bytes              error{sd::frameError};
      error.insert(error.end(), reason.begin(), reason.end());
      frames.push_back(error);
      sd::Join join{sharedOf(peerError), options(chain.id(trusted), 1)};
      CHECK(feed(join, frames));
      std::vector<std::string> notes;
      CHECK_THROWS_WITH(join.finish(notes), std::string{reason});
   }
   CHECK(stored(peerError).first == std::optional{std::pair{BlockNum{28}, chain.id(28)}});
   // ... and from the good stream each of them ends where it should
   for (auto* db : {&base, &tail, &peerError})
   {
      joinWhole(chain, *db, trusted, 1);
      CHECK(stored(*db).second == chain.state(trusted - 1));
   }
   // (the stream goes on to the peer's head; the joiner stops at the
   // trusted block)
   CHECK(whole.back()[0] == sd::frameEnd);
   runsOn(chain, std::move(tail), trusted, 36);
}

TEST_CASE("delta join: a node that is far behind takes the block deltas after its head",
          "[deltas][delta-join]")
{
   TEST_START(logger);
   Chain chain{4};
   // A node that ran every block up to 12 or so, and was stopped.
   chain.nodes.add(AccountNumber{"b"});
   chain.nodes[1].chain().stateDeltas = true;
   chain.nodes.connect_all();
   chain.extend(12);
   REQUIRE(chain.nodes[1].chain().get_head_state()->blockId() ==
           chain.chain().get_head_state()->blockId());
   const BlockNum behind = chain.headNum();
   TempDatabase db = chain.stopLast();

   chain.extend(40);
   const BlockNum trusted = 37;
   // (psinode's join, psibase/deltaJoin.hpp: a database that is past a
   // trusted block must have that block; refused before any connection)
   {
      auto other = chain.id(9);
      other[20] ^= 1;
      try
      {
         http::deltaJoin(sharedOf(db), {.from = "/no/such/socket", .trustedHead = other});
         FAIL("not refused");
      }
      catch (std::runtime_error& e)
      {
         INFO(e.what());
         CHECK(std::string_view{e.what()}.starts_with("block 9 of this database is "));
         CHECK(std::string_view{e.what()}.ends_with(
             ": this database is of another chain or another fork"));
      }
      // and the block itself: the database is past it, nothing to take
      CHECK(http::deltaJoin(sharedOf(db), {.from = "/no/such/socket", .trustedHead = chain.id(9)})
                .kind == http::DeltaJoined::atTrusted);
   }
   {
      sd::Join join{sharedOf(db), options(chain.id(trusted), 5)};
      // it has a state: no set, the block deltas after its head
      CHECK(join.request() == sd::Request{behind, chain.id(behind), false, std::nullopt});
      CHECK(join.blockIdOf(behind) == std::optional{chain.id(behind)});
      CHECK(!join.blockIdOf(behind + 1).has_value());
      const auto frames = chain.serve(join.request());
      // (the stream goes on to the peer's head and ends)
      const auto head = chain.headNum();
      REQUIRE(frames.size() == head - 1 - behind + 1);
      CHECK(count(frames, sd::frameDelta) == frames.size() - 1);
      CHECK(frames.back()[0] == sd::frameEnd);
      // stopped part way, then taken up
      CHECK(!feed(join, frames, 11));
   }
   CHECK(stored(db).first == std::optional{std::pair{behind + 10, chain.id(behind + 10)}});
   {
      const auto synced = joinWhole(chain, db, trusted, 5);
      CHECK(!synced.set.has_value());
      CHECK(synced.from == std::optional{behind + 10});
      CHECK(synced.head == std::optional{std::pair{trusted - 1, chain.id(trusted - 1)}});
      CHECK(synced.deltas == trusted - 1 - (behind + 10));
      CHECK(stored(db).second == chain.state(trusted - 1));
   }
   // A node whose head is not a block of the peer's chain is told so.
   {
      Chain          another{12};
      const BlockNum theirs = 9;
      const auto     ours   = another.id(theirs);
      REQUIRE(ours != chain.id(theirs));
      TempDatabase other;
      {
         sd::Join   join{sharedOf(other), {.trustedHead = another.id(theirs + 1)}};
         const auto frames = another.serve(join.request());
         CHECK(feed(join, frames));
      }
      REQUIRE(stored(other).first == std::optional{std::pair{theirs, ours}});
      {
         sd::Join   join{sharedOf(other), options(chain.id(trusted), 5)};
         const auto frames = chain.serve(join.request());
         REQUIRE(frames.size() == 1);
         CHECK(feed(join, frames));
         std::vector<std::string> notes;
         CHECK_THROWS_WITH(join.finish(notes),
                           "block 9 of this node's chain is not the block the joiner is at");
      }
      // A peer that sends the deltas all the same: the first is of a
      // block that does not build on this node's head, and is refused.
      {
         sd::Join   join{sharedOf(other), options(chain.id(trusted), 1)};
         const auto frames =
             chain.serve(sd::Request{theirs, chain.id(theirs), false, std::nullopt});
         refused([&] { feed(join, frames); }, "does not build on this node's head");
      }
      CHECK(stored(other).first == std::optional{std::pair{theirs, ours}});
   }
   // It runs blocks again, and its merges go on over the blocks it never
   // ran (their deltas are files it was given).
   runsOn(chain, std::move(db), trusted, 48);
}

// A delta of over a megabyte is a file of several chunks: a set's base and
// a merged delta after it come in pieces, and each file is judged when it
// is whole. The rows that large here are the code of verify services: the
// blocks that write them change the consensus, and their headers have the
// code as authCode, which a delta's message does not carry.
TEST_CASE("delta join: deltas of several chunks and headers with authCode are joined across",
          "[deltas][delta-join]")
{
   TEST_START(logger);
   Chain          chain{38, {6, 24, 28, 34}};
   const BlockNum trusted = 30;
   const auto     get32   = [](const sd::Bytes& frame, std::size_t at)
   {
      std::uint32_t value = 0;
      for (int i = 0; i < 4; ++i)
         value |= static_cast<std::uint32_t>(frame[at + i]) << (8 * i);
      return value;
   };
   // The blocks that installed a module: their deltas are large, and
   // their headers have the code.
   for (BlockNum n : chain.large)
   {
      INFO("block " << n);
      CHECK(std::filesystem::file_size(sd::blockDeltaFile(chain.deltas(), chain.id(n))) >
            Chain::largeSize);
      auto block = chain.chain().get_block_by_num(n);
      REQUIRE(block);
      const auto header = (*block)->block().header().unpack();
      REQUIRE(header.authCode.has_value());
      REQUIRE(header.authCode->size() == 1);
      CHECK(header.authCode->front().code.size() > Chain::largeSize);
   }

   const auto whole = chain.serve(sd::Request{1, std::nullopt, true, trusted});
   REQUIRE(whole.size() >= 8);
   REQUIRE(whole[0][0] == sd::frameSet);
   CHECK(get32(whole[0], 1) == 27);
   // The set at block 27: its base is of three chunks or more (the code
   // of block 6), and so is a delta after the base (that of block 21).
   std::map<std::uint32_t, std::size_t> chunksOf;
   for (const auto& frame : whole)
      if (frame[0] == sd::frameChunk)
      {
         CHECK(frame.size() <= 9 + (1 << 20));
         ++chunksOf[get32(frame, 1)];
      }
   REQUIRE(chunksOf.size() >= 2);
   {
      std::string shape;
      for (const auto& [entry, chunks] : chunksOf)
         shape += " " + std::to_string(chunks);
      INFO("the set at block 27, chunks of each delta:" << shape);
      CHECK(count(whole, sd::frameChunk) >= 8);
   }
   CHECK(chunksOf.at(0) >= 3);
   CHECK(std::ranges::count_if(chunksOf, [](const auto& entry)
                               { return entry.first != 0 && entry.second >= 3; }) >= 1);
   // The message of the block before one whose header has code is small:
   // it holds that header without the code, and the id of those bytes is
   // the block's id.
   const auto firstDelta = position(whole, sd::frameDelta, 0);
   {
      // (block 27's message has the header of block 28)
      const auto& frame = whole[firstDelta];
      CHECK(frame.size() < (64 << 10));
      const auto delta = sd::readDeltaFrame(frame);
      CHECK(delta.blockNum == 27);
      CHECK(!delta.nextHeader.authCode.has_value());
      CHECK(delta.nextId == chain.id(28));
      // and block 28's own is its delta, which is large
      CHECK(whole[firstDelta + 1].size() > Chain::largeSize);
   }

   // The whole join.
   TempDatabase              db;
   std::vector<sd::Progress> events;
   {
      const auto synced = joinWhole(chain, db, trusted, 2, &events);
      REQUIRE(synced.set.has_value());
      CHECK(synced.set->checkpoint == 27);
      CHECK(synced.set->deltas == chunksOf.size());
      CHECK(synced.set->bytes > 2 * Chain::largeSize);
      CHECK(synced.deltas == 2);
      CHECK(synced.deltaBytes > Chain::largeSize);
      CHECK(static_cast<std::size_t>(std::ranges::count_if(
                events, [](const sd::Progress& event)
                { return event.kind == sd::Progress::chunk; })) == count(whole, sd::frameChunk));
      const auto [head, state] = stored(db);
      CHECK(head == std::optional{std::pair{trusted - 1, chain.id(trusted - 1)}});
      CHECK(state == chain.state(trusted - 1));
   }

   // Stopped after any message of the set, and after the delta of its
   // last block: no state before that delta, the set's state after it.
   for (std::size_t stop = 0; stop <= firstDelta + 1; ++stop)
   {
      INFO("stopped after " << stop << " messages");
      TempDatabase part;
      {
         sd::Join join{sharedOf(part), options(chain.id(trusted), 1)};
         CHECK(!feed(join, whole, stop));
      }
      const auto [before, state] = stored(part);
      if (stop <= firstDelta)
      {
         CHECK(!before.has_value());
         CHECK(state.rows == 0);
      }
      else
      {
         CHECK(before == std::optional{std::pair{BlockNum{27}, chain.id(27)}});
         CHECK(state == chain.state(27));
      }
      const auto synced = joinWhole(chain, part, trusted, 1);
      CHECK(synced.set.has_value() == !before.has_value());
      const auto [after, joined] = stored(part);
      CHECK(after == std::optional{std::pair{trusted - 1, chain.id(trusted - 1)}});
      CHECK(joined == chain.state(trusted - 1));
   }

   // A byte of a chunk in the middle of a file: the file is refused when
   // its last chunk has come, not before, and nothing of the set is
   // applied.
   const auto spoiledAt = [&](std::uint32_t entry)
   {
      INFO("a middle chunk of delta " << entry << " of the set");
      std::size_t middle = 0, last = 0;
      for (std::size_t i = 0; i < whole.size(); ++i)
         if (whole[i][0] == sd::frameChunk && get32(whole[i], 1) == entry)
         {
            if (get32(whole[i], 5) == 1)
               middle = i;
            last = i;
         }
      REQUIRE(middle != 0);
      REQUIRE(last > middle);
      auto frames = whole;
      frames[middle][frames[middle].size() / 2] ^= 0x10;
      TempDatabase part;
      {
         sd::Join join{sharedOf(part), options(chain.id(trusted), 1)};
         // every message before the file's last is taken
         CHECK(!feed(join, frames, last));
         refused([&] { join.frame(frames[last]); }, "is not the one the set names");
      }
      CHECK(!stored(part).first.has_value());
      const auto merged = sd::mergedDirectory(sd::deltasDirectory(sharedOf(part).directory()));
      for (const auto& file : std::filesystem::directory_iterator{merged})
         CHECK(file.path().extension() == ".delta");
      // and from the good stream it joins
      joinWhole(chain, part, trusted, 1);
      CHECK(stored(part).second == chain.state(trusted - 1));
   };
   spoiledAt(0);
   spoiledAt(std::ranges::find_if(chunksOf, [](const auto& entry)
                                  { return entry.first != 0 && entry.second >= 3; })
                 ->first);

   // A set whose checkpoint is within a change of the consensus is not
   // joined from (its state does not hold the auth services of the
   // producers that are leaving): the set at block 35, after block 34
   // began a change. Nothing is applied.
   {
      const BlockNum later = 38;
      REQUIRE(chain.headNum() >= later);
      TempDatabase part;
      {
         sd::Join   join{sharedOf(part), options(chain.id(later), 1)};
         const auto frames = chain.serve(join.request());
         REQUIRE(frames[0][0] == sd::frameSet);
         CHECK(get32(frames[0], 1) == 35);
         const auto headDelta = position(frames, sd::frameDelta, 0);
         CHECK(!feed(join, frames, headDelta));
         CHECK(refused([&] { join.frame(frames[headDelta]); }, "within a change of consensus") ==
               "the delta set at block 35: delta set: the checkpoint is within a change of "
               "consensus: such a set cannot be joined from, an older one can");
         CHECK(join.withinChange() == std::optional{BlockNum{35}});
      }
      CHECK(!stored(part).first.has_value());
      CHECK(stored(part).second.rows == 0);
      // (a set from before the change is taken)
      joinWhole(chain, part, trusted, 1);
      CHECK(stored(part).second == chain.state(trusted - 1));
   }

   // With no set: every block's delta from the chain's first, in groups
   // of four, across the changes of the consensus at blocks 6, 21 and 28.
   TempDatabase byBlocks;
   {
      sd::Join join{sharedOf(byBlocks),
                    {.trustedHead = chain.id(trusted), .batch = {4, 8 << 20}}};
      CHECK(join.request() == sd::Request{});
      const auto frames = chain.serve(join.request());
      REQUIRE(frames.size() >= trusted - 2);
      for (BlockNum n : chain.large)
      {
         INFO("block " << n);
         if (n >= trusted)
            continue;
         // (the first message is of block 2)
         CHECK(frames[n - 1 - 2].size() < (128 << 10));
         CHECK(sd::readDeltaFrame(frames[n - 1 - 2]).nextId == chain.id(n));
         CHECK(frames[n - 2].size() > Chain::largeSize);
      }
      CHECK(feed(join, frames));
      std::vector<std::string> notes;
      const auto               synced = join.finish(notes);
      CHECK(!synced.set.has_value());
      CHECK(synced.deltas == trusted - 2);
      CHECK(synced.head == std::optional{std::pair{trusted - 1, chain.id(trusted - 1)}});
   }
   CHECK(stored(byBlocks).second == chain.state(trusted - 1));

   // Both go on as nodes.
   runsOn(chain, std::move(db), trusted, 43);
   runsOn(chain, std::move(byBlocks), trusted, 48);
}

namespace
{
   namespace beast = boost::beast;
   namespace bhttp = boost::beast::http;
   namespace bws   = boost::beast::websocket;
   using LocalSocket    = boost::asio::local::stream_protocol;
   using LocalWebSocket = bws::stream<http::local_stream>;
   const std::string adminHost = "x-admin.psibase.localhost";

   // What psinode's HTTP server does with the targets of a node that
   // gives deltas, on a unix socket of the test's: the stream is the
   // server's own session (websocket_delta_stream_session) and the reads
   // are the node's (http::deltaStreamConfig). What is not in this: the
   // routing of psinode itself (handle_request.cpp), which a request
   // reaches through the chain's admin service.
   struct DeltaServer
   {
      boost::asio::io_context                    ioc;
      LocalSocket::acceptor                      acceptor{ioc};
      std::shared_ptr<http::delta_stream_config> config;
      TempDir                                    dir{"psibase-delta-socket"};
      std::string                                address;
      std::thread                                thread;

      struct Connection : std::enable_shared_from_this<Connection>
      {
         DeltaServer&                               server;
         http::local_stream                         stream;
         beast::flat_buffer                         buffer;
         bhttp::request<bhttp::string_body>         request;
         bhttp::response<bhttp::vector_body<char>>  response;
         std::optional<LocalWebSocket>              upgraded;
         Connection(DeltaServer& server, LocalSocket::socket&& socket)
             : server(server), stream(std::move(socket))
         {
         }
         void run()
         {
            bhttp::async_read(stream, buffer, request,
                              [self = shared_from_this()](boost::system::error_code ec, std::size_t)
                              {
                                 if (!ec)
                                    self->answer();
                              });
         }
         void answer()
         {
            const std::string target{request.target().data(), request.target().size()};
            if (bws::is_upgrade(request) && target == http::stateDeltaStreamTarget)
            {
               upgraded.emplace(std::move(stream));
               upgraded->async_accept(
                   request,
                   [self = shared_from_this()](boost::system::error_code ec)
                   {
                      if (ec)
                         return;
                      using Session = http::websocket_delta_stream_session<LocalWebSocket>;
                      Session::run(std::make_shared<Session>(std::move(*self->upgraded),
                                                             self->server.config));
                   });
               return;
            }
            response.version(11);
            response.keep_alive(false);
            std::optional<std::vector<char>> body;
            if (target.starts_with(http::stateDeltaTarget))
               body = server.config->get(
                   std::string_view{target}.substr(http::stateDeltaTarget.size()));
            else if (target.starts_with(http::deltaSetProofTarget))
               body = server.config->proof(
                   std::string_view{target}.substr(http::deltaSetProofTarget.size()));
            else if (target == http::stateDeltaStreamsTarget)
            {
               const auto text = "{\"threads\":" + std::to_string(server.config->threads->now()) +
                                 ",\"read\":" + std::to_string(server.config->read()) + "}";
               body.emplace(text.begin(), text.end());
            }
            response.result(body ? bhttp::status::ok : bhttp::status::not_found);
            if (body)
               response.body() = std::move(*body);
            response.prepare_payload();
            bhttp::async_write(stream, response,
                               [self = shared_from_this()](boost::system::error_code, std::size_t)
                               {
                                  boost::system::error_code ignored;
                                  self->stream.socket().shutdown(LocalSocket::socket::shutdown_both,
                                                                 ignored);
                               });
         }
      };

      DeltaServer(SharedDatabase shared, const std::filesystem::path& deltas)
          : config(http::deltaStreamConfig(std::move(shared), deltas, 0ms))
      {
         std::filesystem::create_directories(dir.path);
         address = (dir.path / "s").string();
         acceptor.open();
         acceptor.bind(LocalSocket::endpoint{address});
         acceptor.listen();
         accept();
         thread = std::thread{[this] { ioc.run(); }};
      }
      ~DeltaServer()
      {
         // (as server_impl::stop: the streams end, then the connections)
         config->threads->stop();
         ioc.stop();
         thread.join();
      }
      void accept()
      {
         acceptor.async_accept(
             [this](boost::system::error_code ec, LocalSocket::socket socket)
             {
                if (ec)
                   return;
                std::make_shared<Connection>(*this, std::move(socket))->run();
                accept();
             });
      }
   };

   // A joiner's connection that the test holds itself
   struct RawJoiner
   {
      boost::asio::io_context ioc;
      LocalWebSocket          socket{ioc};
      explicit RawJoiner(const std::string& address)
      {
         beast::get_lowest_layer(socket).socket().connect(LocalSocket::endpoint{address});
         socket.read_message_max(std::size_t{1} << 30);
         socket.handshake(adminHost, std::string(http::stateDeltaStreamTarget));
      }
      void say(const std::string& text)
      {
         socket.text(true);
         socket.write(boost::asio::buffer(text));
      }
      // The next message, or the reason the node closed with
      std::variant<sd::Bytes, std::string> next()
      {
         beast::flat_buffer        buffer;
         boost::system::error_code ec;
         socket.read(buffer, ec);
         if (ec)
            return std::string{socket.reason().reason.c_str()} + " (" +
                   std::to_string(socket.reason().code) + ")";
         const auto  data  = buffer.cdata();
         const auto* bytes = static_cast<const unsigned char*>(data.data());
         return sd::Bytes(bytes, bytes + data.size());
      }
   };

   template <typename F>
   bool eventually(F&& f, std::chrono::milliseconds limit = 5000ms)
   {
      const auto until = std::chrono::steady_clock::now() + limit;
      while (!f())
      {
         if (std::chrono::steady_clock::now() > until)
            return false;
         std::this_thread::sleep_for(20ms);
      }
      return true;
   }

   template <typename F>
   std::string failed(F&& f)
   {
      try
      {
         f();
      }
      catch (std::runtime_error& e)
      {
         return e.what();
      }
      FAIL("did not fail");
      return {};
   }
}  // namespace

// The join as psinode makes it at its start (--delta-sync-from,
// --trusted-head; psibase/deltaJoin.hpp), over a socket: the node's reads,
// the stream through the HTTP server's session, and the joiner's client.
TEST_CASE("delta join: a node joins over a socket as psinode does at its start",
          "[deltas][delta-join][socket]")
{
   TEST_START(logger);
   Chain          chain{38, {6, 24}};
   const BlockNum trusted = 30;
   DeltaServer    server{chain.shared(), chain.deltas()};
   const auto&    address = server.address;
   const auto     target  = [](const std::string& rest)
   { return std::string(http::stateDeltaTarget) + rest; };

   CHECK(http::deltaAdminHost(address, std::nullopt) == adminHost);
   CHECK(http::deltaAdminHost("127.0.0.1:8080", std::nullopt) == "x-admin.127.0.0.1:8080");
   CHECK(http::deltaAdminHost("127.0.0.1:8080", std::string{"admin.example"}) == "admin.example");

   // The reads a joiner makes.
   {
      const auto header = http::deltaHttpGet(address, adminHost, target("29/next-header"));
      REQUIRE(header.has_value());
      CHECK(packedHeaderBlockId(*header) == chain.id(30));
      // (block 24 has the code of a verify service in its header: the
      // read gives the header without it, whose hash is the block's id)
      const auto withCode = http::deltaHttpGet(address, adminHost, target("23/next-header"));
      REQUIRE(withCode.has_value());
      CHECK(withCode->size() < 4096);
      CHECK(packedHeaderBlockId(*withCode) == chain.id(24));
      const auto delta = http::deltaHttpGet(address, adminHost, target("24"));
      REQUIRE(delta.has_value());
      CHECK(delta->size() > Chain::largeSize);
      const auto file = readBytes(sd::blockDeltaFile(chain.deltas(), chain.id(24)));
      CHECK(std::ranges::equal(*delta, file, [](char a, unsigned char b)
                               { return static_cast<unsigned char>(a) == b; }));
      const auto block = http::deltaHttpGet(address, adminHost, target("9/block"));
      REQUIRE(block.has_value());
      CHECK(psio::from_pssz<Block>(*block).header.blockNum == 9);
      // no such block, no block after the head, not a number
      const auto head = std::to_string(chain.headNum());
      CHECK(!http::deltaHttpGet(address, adminHost, target("999/next-header")).has_value());
      CHECK(!http::deltaHttpGet(address, adminHost, target(head + "/next-header")).has_value());
      CHECK(!http::deltaHttpGet(address, adminHost, target(head)).has_value());
      CHECK(!http::deltaHttpGet(address, adminHost, target("nine")).has_value());
      CHECK(!http::deltaHttpGet(address, adminHost, target("9/other")).has_value());
      // no node at the address
      CHECK(failed([&] { http::deltaHttpGet(address + "-none", adminHost, target("9")); })
                .starts_with(address + "-none: "));
   }

   // What is refused before a connection is made.
   {
      TempDatabase db;
      CHECK(http::deltaJoin(sharedOf(db), {}).kind == http::DeltaJoined::notAsked);
      CHECK(failed([&] { http::deltaJoin(sharedOf(db), {.trustedHead = chain.id(trusted)}); })
                .starts_with("trusted-head or trusted-genesis is given without delta-sync-from"));
      CHECK(failed([&] { http::deltaJoin(sharedOf(db), {.from = address}); })
                .starts_with("delta-sync-from needs trusted-genesis or trusted-head: "));
      CHECK(failed([&] { http::deltaJoin(sharedOf(db), {.from = address, .trustedHead = chain.id(2)}); })
                .ends_with("is block 2: a block after the chain's first is needed"));
      CHECK(!stored(db).first.has_value());
   }
   // A trusted block that is not the node's block of that number, and
   // one the node's chain does not reach: nothing is applied.
   {
      TempDatabase db;
      auto         other = chain.id(trusted);
      other[20] ^= 1;
      const auto wrong =
          failed([&] { http::deltaJoin(sharedOf(db), {.from = address, .trustedHead = other}); });
      INFO(wrong);
      CHECK(wrong.find("not the trusted block") != std::string::npos);
      CHECK(wrong.ends_with("the node is on another chain or another fork. Nothing was applied"));
      auto           beyond = chain.id(trusted);
      const BlockNum number = chain.headNum() + 10;
      for (int i = 0; i < 4; ++i)
         beyond[i] = static_cast<std::uint8_t>(number >> (24 - 8 * i));
      const auto none =
          failed([&] { http::deltaJoin(sharedOf(db), {.from = address, .trustedHead = beyond}); });
      INFO(none);
      CHECK(none.find("the node does not have block " + std::to_string(number)) !=
            std::string::npos);
      CHECK(!stored(db).first.has_value());
      CHECK(stored(db).second.rows == 0);
   }

   // The join of an empty database: the set at block 27, whose base and
   // last delta are of several messages, and the tail.
   TempDatabase db;
   {
      const auto joined =
          http::deltaJoin(sharedOf(db), {.from = address, .trustedHead = chain.id(trusted)});
      CHECK(joined.kind == http::DeltaJoined::joined);
      CHECK(joined.head == trusted - 1);
      CHECK(joined.fromSet == std::optional{std::uint32_t{27}});
      CHECK(joined.deltas == 2);
      const auto [head, state] = stored(db);
      CHECK(head == std::optional{std::pair{trusted - 1, chain.id(trusted - 1)}});
      CHECK(state == chain.state(trusted - 1));
   }
   // Started again with the same options: nothing to take. With a later
   // trusted block: within the threshold it is left to the blocks; past
   // it the block deltas after the head are taken.
   {
      const auto again =
          http::deltaJoin(sharedOf(db), {.from = address, .trustedHead = chain.id(trusted)});
      CHECK(again.kind == http::DeltaJoined::atTrusted);
      const auto near =
          http::deltaJoin(sharedOf(db), {.from = address, .trustedHead = chain.id(35)});
      CHECK(near.kind == http::DeltaJoined::near);
      CHECK(near.behind == 5);
      CHECK(stored(db).first == std::optional{std::pair{trusted - 1, chain.id(trusted - 1)}});
      const auto far = http::deltaJoin(
          sharedOf(db), {.from = address, .trustedHead = chain.id(35), .threshold = 4});
      CHECK(far.kind == http::DeltaJoined::joined);
      CHECK(far.head == 34);
      CHECK(!far.fromSet.has_value());
      CHECK(far.deltas == 5);
      const auto [head, state] = stored(db);
      CHECK(head == std::optional{std::pair{BlockNum{34}, chain.id(34)}});
      CHECK(state == chain.state(34));
      // (a database that joined by deltas holds no block at or below its
      // head: a trusted block below it cannot be held against anything,
      // and nothing is taken. One that ran its blocks is held to it: the
      // case of the node that is far behind.)
      auto other = chain.id(33);
      other[20] ^= 1;
      CHECK(http::deltaJoin(sharedOf(db), {.from = address, .trustedHead = other}).kind ==
            http::DeltaJoined::atTrusted);
   }

   // The mark of a join that did not finish
   // (doc/consensus/state-deltas.md, section 12). The joins above ended
   // at their blocks and left none. A database with the mark is
   // continued by deltas however near the trusted block is; a join that
   // finds it at its block removes a mark that was left; and one whose
   // head is not the node's block of that number is of another chain:
   // nothing is applied to it.
   {
      CHECK(!sd::joinIsUnfinished(sharedOf(db).root()));
      TempDatabase marked;
      const auto   root = sharedOf(marked).root();
      CHECK(http::deltaJoin(sharedOf(marked), {.from = address, .trustedHead = chain.id(trusted)})
                .kind == http::DeltaJoined::joined);
      CHECK(!sd::joinIsUnfinished(root));
      // (as a join to the block before 35 that was stopped at block 29:
      // without the mark this is within the threshold and left to the
      // blocks, as above)
      sd::markJoin(root, chain.id(35));
      const auto continued =
          http::deltaJoin(sharedOf(marked), {.from = address, .trustedHead = chain.id(35)});
      CHECK(continued.kind == http::DeltaJoined::joined);
      CHECK(continued.head == 34);
      CHECK(continued.deltas == 5);
      CHECK(!sd::joinIsUnfinished(root));
      CHECK(stored(marked).second == chain.state(34));
      // (it ended, and was stopped before its mark went)
      sd::markJoin(root, chain.id(35));
      CHECK(http::deltaJoin(sharedOf(marked), {.from = address, .trustedHead = chain.id(35)})
                .kind == http::DeltaJoined::atTrusted);
      CHECK(!sd::joinIsUnfinished(root));

      // A database a join of another chain did not finish on
      Chain        other{30};
      DeltaServer  otherServer{other.shared(), other.deltas()};
      TempDatabase foreign;
      const auto   foreignRoot = sharedOf(foreign).root();
      CHECK(http::deltaJoin(sharedOf(foreign),
                            {.from = otherServer.address, .trustedHead = other.id(30)})
                .kind == http::DeltaJoined::joined);
      REQUIRE(other.id(29) != chain.id(29));
      sd::markJoin(foreignRoot, other.id(30));
      auto hex = [](const Checksum256& id) { return psio::to_hex(id.begin(), id.end()); };
      const auto refusal = failed(
          [&] { http::deltaJoin(sharedOf(foreign), {.from = address, .trustedHead = chain.id(35)}); });
      CHECK(refusal ==
            "this database holds a join by deltas that did not finish, and it is not of the "
            "chain the options name: block 29 of it is " +
                hex(other.id(29)) + ", and " + address + " has " + hex(chain.id(29)) +
                ". Nothing was applied");
      CHECK(sd::joinIsUnfinished(foreignRoot));
      CHECK(stored(foreign).first == std::optional{std::pair{BlockNum{29}, other.id(29)}});
      CHECK(stored(foreign).second == other.state(29));
      // (the node the join was from continues it)
      CHECK(http::deltaJoin(sharedOf(foreign),
                            {.from = otherServer.address, .trustedHead = other.id(30)})
                .kind == http::DeltaJoined::atTrusted);
      CHECK(!sd::joinIsUnfinished(foreignRoot));
   }

   // What is not a request closes the connection with the reason, and so
   // does a second request.
   {
      RawJoiner joiner{address};
      joiner.say("after 1");
      const auto answer = joiner.next();
      REQUIRE(std::holds_alternative<std::string>(answer));
      CHECK(std::get<std::string>(answer) == "not JSON (1008)");
   }
   {
      RawJoiner  joiner{address};
      const auto below = chain.id(chain.headNum() - 1);
      joiner.say(sd::Request{chain.headNum() - 1, below, false, std::nullopt}.toText());
      // (a joiner at the block below the head is given the end at once)
      const auto end = joiner.next();
      REQUIRE(std::holds_alternative<sd::Bytes>(end));
      CHECK(std::get<sd::Bytes>(end)[0] == sd::frameEnd);
      joiner.say("{\"after\":1}");
      const auto answer = joiner.next();
      REQUIRE(std::holds_alternative<std::string>(answer));
      CHECK(std::get<std::string>(answer) == "the stream has begun (1008)");
   }
   CHECK(eventually([&] { return server.config->threads->now() == 0; }));

   // A joiner that does not read: the stream's thread reads ahead what
   // the connection may hold and no more, and nothing else waits for it.
   // When the joiner is gone the thread is free again.
   {
      const auto before = sd::streamMessagesRead();
      RawJoiner  idle{address};
      idle.say("{\"after\":1}");
      // (the delta of block 6 is larger than what the socket takes
      // unread: it is the fifth message, and the stream stands behind it)
      std::uint64_t read = 0;
      REQUIRE(eventually([&] { return sd::streamMessagesRead() - before >= 5; }));
      for (int i = 0; i < 10; ++i)
      {
         std::this_thread::sleep_for(50ms);
         read = sd::streamMessagesRead() - before;
      }
      INFO(read << " messages read for a joiner that reads none");
      CHECK(read <= 5 + server.config->outbox + 1);
      CHECK(read < chain.headNum() - 2);
      CHECK(server.config->threads->now() == 1);
      // The node goes on meanwhile: its reads are answered, and another
      // joiner is given its whole stream.
      CHECK(http::deltaHttpGet(address, adminHost, target("9")).has_value());
      const auto status =
          http::deltaHttpGet(address, adminHost, std::string(http::stateDeltaStreamsTarget));
      REQUIRE(status.has_value());
      CHECK(std::string(status->begin(), status->end()).starts_with("{\"threads\":1,\"read\":"));
      TempDatabase other;
      CHECK(http::deltaJoin(sharedOf(other), {.from = address, .trustedHead = chain.id(trusted)})
                .kind == http::DeltaJoined::joined);
      CHECK(sd::streamMessagesRead() - before >= read);
      CHECK(server.config->threads->now() == 1);
      // (the joiner that read nothing took a message when it was asked)
      const auto first = idle.next();
      REQUIRE(std::holds_alternative<sd::Bytes>(first));
      CHECK(sd::readDeltaFrame(std::get<sd::Bytes>(first)).blockNum == 2);
   }
   CHECK(eventually([&] { return server.config->threads->now() == 0; }));

   // A server that stops while a joiner that does not read is connected:
   // the stream's thread is ended by the server, not by the joiner.
   {
      DeltaServer stopping{chain.shared(), chain.deltas()};
      RawJoiner   idle{stopping.address};
      idle.say("{\"after\":1}");
      REQUIRE(eventually([&] { return stopping.config->threads->now() == 1; }));
      std::this_thread::sleep_for(100ms);
      // (the destructor returns)
   }

   // The node: it runs the blocks from the trusted one on.
   runsOn(chain, std::move(db), 35, 44);
}

// A set whose checkpoint is within a change of the consensus cannot be
// joined from, and the joiner takes the newest set before it by itself
// (doc/consensus/state-deltas.md, section 12). The chain: a change of the
// consensus begun at block 30 and another at block 34, so that the sets
// at blocks 31 and 35 are both within a change and the set at block 27 is
// not. The trusted block is 38.
//
// The first part is by messages alone: with the trusted block's id, what
// the joiner asks (the text of its request) and what it is answered (the
// stream's messages) are all that goes in. PSIBASE_TEST_JOIN_FALLBACK_VECTOR
// names a file they are written to as JSON, with what came of each
// request and the head and state at the end: the case as a joiner of
// either node can be run through it.
TEST_CASE("delta join: a joiner given a set within a change of consensus takes the newest set "
          "before it",
          "[deltas][delta-join][fallback]")
{
   TEST_START(logger);
   Chain          chain{40, {}, {30, 34}};
   const BlockNum trusted = 38;
   // (what the case stands on)
   for (BlockNum n : {30u, 31u, 34u, 35u})
      CHECK(chain.within.contains(n));
   CHECK(!chain.within.contains(27));
   for (std::uint32_t checkpoint : {27u, 31u, 35u})
      CHECK(chain.sets().contains(checkpoint));

   const std::string withinChange =
       "delta set: the checkpoint is within a change of consensus: such a set cannot be joined "
       "from, an older one can";
   CHECK(std::string_view{sd::setWithinChange} == withinChange);

   // One request of the joiner and what came of it
   struct Step
   {
      std::string             request;
      std::vector<sd::Bytes>  frames;
      // The messages taken: all a join that ended needed, or those
      // before the one that was refused
      std::size_t             taken = 0;
      std::string             refusal;
      std::optional<BlockNum> within;
   };
   std::vector<Step>       steps;
   TempDatabase            db;
   const auto              root = sharedOf(db).root();
   std::optional<BlockNum> setBefore;
   sd::Synced              synced;
   for (bool joined = false; !joined;)
   {
      REQUIRE(steps.size() < 3);
      auto joinOptions      = options(chain.id(trusted), 4);
      joinOptions.setBefore = setBefore;
      sd::Join join{sharedOf(db), joinOptions};
      Step     step{.request = join.request().toText()};
      // (what a node answers that text with)
      step.frames = chain.serve(sd::Request::fromText(step.request));
      try
      {
         bool done = false;
         while (!done)
         {
            REQUIRE(step.taken < step.frames.size());
            done = join.frame(step.frames[step.taken]);
            ++step.taken;
         }
         // (the mark is there until the join has ended as it should)
         CHECK(sd::joinIsUnfinished(root));
         std::vector<std::string> notes;
         synced = join.finish(notes);
         CHECK(!sd::joinIsUnfinished(root));
         joined = true;
      }
      catch (sd::Fault& e)
      {
         step.refusal = e.what();
         step.within  = join.withinChange();
         // Nothing of the set is applied, and a database that had no
         // state has no join in it.
         CHECK(!join.head().has_value());
         CHECK(!join.isMarked());
         REQUIRE(step.within.has_value());
         setBefore = step.within;
      }
      if (!joined)
      {
         const auto [head, state] = stored(db);
         CHECK(!head.has_value());
         CHECK(state.rows == 0);
         CHECK(!sd::joinIsUnfinished(root));
         // Nothing of the refused set is left: a node that started on
         // this store would give it to no joiner.
         holdsNothingOfASet(db);
      }
      steps.push_back(std::move(step));
   }
   REQUIRE(steps.size() == 3);
   const auto setOf = [](const Step& step)
   {
      REQUIRE(step.frames[0][0] == sd::frameSet);
      std::uint32_t checkpoint = 0;
      for (int i = 0; i < 4; ++i)
         checkpoint |= static_cast<std::uint32_t>(step.frames[0][1 + i]) << (8 * i);
      return checkpoint;
   };
   // The newest set below the trusted block: within the change begun at
   // block 34. The joiner has all of it before it can tell (the node that
   // serves offers the newest below a block): it is refused at the delta
   // of its last block, the message after the set's last piece.
   CHECK(steps[0].request == "{\"after\":1,\"set\":true,\"before\":38}");
   CHECK(setOf(steps[0]) == 35);
   CHECK(steps[0].taken == position(steps[0].frames, sd::frameDelta, 0));
   CHECK(steps[0].refusal == "the delta set at block 35: " + withinChange);
   CHECK(steps[0].within == std::optional{BlockNum{35}});
   // The newest before that one: within the change begun at block 30.
   CHECK(steps[1].request == "{\"after\":1,\"set\":true,\"before\":35}");
   CHECK(setOf(steps[1]) == 31);
   CHECK(steps[1].taken == position(steps[1].frames, sd::frameDelta, 0));
   CHECK(steps[1].refusal == "the delta set at block 31: " + withinChange);
   CHECK(steps[1].within == std::optional{BlockNum{31}});
   // The set at block 27, and the block deltas after it through both
   // changes, to the block before the trusted one.
   CHECK(steps[2].request == "{\"after\":1,\"set\":true,\"before\":31}");
   CHECK(setOf(steps[2]) == 27);
   CHECK(steps[2].refusal.empty());
   REQUIRE(synced.set.has_value());
   CHECK(synced.set->checkpoint == 27);
   CHECK(synced.deltas == trusted - 1 - 27);
   CHECK(synced.head == std::optional{std::pair{trusted - 1, chain.id(trusted - 1)}});
   {
      const auto [head, state] = stored(db);
      CHECK(head == std::optional{std::pair{trusted - 1, chain.id(trusted - 1)}});
      CHECK(state == chain.state(trusted - 1));
      CHECK(!sd::joinIsUnfinished(root));
      // What it would give a joiner that asks: the set it joined from,
      // and nothing of the two it refused.
      CHECK(keptSets(db) == std::vector<std::uint32_t>{27});
   }
   if (const char* file = std::getenv("PSIBASE_TEST_JOIN_FALLBACK_VECTOR"))
   {
      // (lower-case hex, as the vectors of doc/consensus/vectors have
      // bytes and ids)
      const auto hex = [](const auto& bytes)
      {
         static const char digits[] = "0123456789abcdef";
         std::string       out;
         for (auto b : bytes)
         {
            out += digits[static_cast<unsigned char>(b) >> 4];
            out += digits[static_cast<unsigned char>(b) & 15];
         }
         return out;
      };
      const auto quoted = [](std::string_view text)
      {
         std::string out = "\"";
         for (char c : text)
         {
            if (c == '"' || c == '\\')
               out += '\\';
            out += c;
         }
         return out + "\"";
      };
      const auto&   state = chain.state(trusted - 1);
      std::ofstream out{file, std::ios::trunc};
      out << "{\n  \"trusted\": \"" << hex(chain.id(trusted)) << "\",\n  \"steps\": [\n";
      for (std::size_t i = 0; i < steps.size(); ++i)
      {
         const auto& step = steps[i];
         out << "    {\n      \"request\": " << quoted(step.request) << ",\n      \"frames\": [\n";
         for (std::size_t f = 0; f < step.frames.size(); ++f)
            out << "        \"" << hex(step.frames[f]) << "\""
                << (f + 1 < step.frames.size() ? ",\n" : "\n");
         out << "      ],\n      \"taken\": " << step.taken << ",\n      \"refused\": "
             << (step.refusal.empty() ? std::string{"null"} : quoted(step.refusal)) << "\n    }"
             << (i + 1 < steps.size() ? ",\n" : "\n");
      }
      out << "  ],\n  \"head\": {\"number\": " << trusted - 1 << ", \"id\": \""
          << hex(chain.id(trusted - 1)) << "\"},\n  \"state\": {\"rows\": " << state.rows
          << ", \"sha256\": \"" << hex(state.hash) << "\"}\n}\n";
      out.close();
      REQUIRE(out.good());
   }

   // A node that answers with the set that was refused, or a later one,
   // is not asked again: a set from before one that was refused is below
   // it. It is refused at its first message, before anything of it is
   // taken.
   {
      TempDatabase other;
      auto         joinOptions = options(chain.id(trusted), 4);
      joinOptions.setBefore    = 35;
      sd::Join join{sharedOf(other), joinOptions};
      CHECK(refused([&] { join.frame(steps[0].frames[0]); }, "not below block 35") ==
            "the delta set is at block 35, which is not below block 35, where a set was asked "
            "for from before: nothing of it is applied");
      CHECK(!join.withinChange().has_value());
      CHECK(!join.isMarked());
      CHECK(!stored(other).first.has_value());
      CHECK(stored(other).second.rows == 0);
      holdsNothingOfASet(other);
   }
   // The join that runs by itself gives up on such a node, and after 16
   // sets in turn that are within a change, whatever the node answers.
   {
      const std::string address   = "node:1";
      std::uint32_t     fallbacks = 0;
      // (the first set that was refused: nothing was asked for from
      // before a block)
      http::deltaFallBack(address, fallbacks, std::nullopt, 35);
      http::deltaFallBack(address, fallbacks, BlockNum{35}, 31);
      CHECK(fallbacks == 2);
      for (BlockNum given : {31u, 40u})
         CHECK(failed([&] { http::deltaFallBack(address, fallbacks, BlockNum{31}, given); }) ==
               "node:1: the delta set is at block " + std::to_string(given) +
                   ", which is not below block 31, where a set was asked for from before: "
                   "nothing of it is applied");
      fallbacks = 0;
      std::optional<BlockNum> before;
      BlockNum                checkpoint = 1000;
      for (std::uint32_t turn = 1; turn <= http::deltaMaxFallbacks; ++turn)
      {
         http::deltaFallBack(address, fallbacks, before, checkpoint);
         CHECK(fallbacks == turn);
         before = checkpoint;
         checkpoint -= 4;
      }
      CHECK(http::deltaMaxFallbacks == 16);
      CHECK(failed([&] { http::deltaFallBack(address, fallbacks, before, checkpoint); }) ==
            "node:1: 16 delta sets in turn, down to the one at block 936, are within a change "
            "of the producers and cannot be joined from: the join is given up. Nothing was "
            "applied");
   }
   // What is asked: from before the lower of the two; from before the
   // block alone where no block is trusted.
   {
      TempDatabase other;
      const auto   asked = [&](sd::JoinOptions joinOptions)
      {
         sd::Join join{sharedOf(other), std::move(joinOptions)};
         return join.request();
      };
      CHECK(asked({.fromSet = true, .trustedHead = chain.id(trusted), .setBefore = 39}) ==
            sd::Request{1, std::nullopt, true, trusted});
      CHECK(asked({.fromSet = true, .setBefore = 35}) == sd::Request{1, std::nullopt, true, 35});
      // (with no set asked for, none is)
      CHECK(asked({.trustedHead = chain.id(trusted), .setBefore = 35}) == sd::Request{});
   }

   // As psinode joins at its start, over a socket: the same, by itself.
   DeltaServer server{chain.shared(), chain.deltas()};
   {
      TempDatabase viaSocket;
      const auto   joined = http::deltaJoin(
          sharedOf(viaSocket), {.from = server.address, .trustedHead = chain.id(trusted)});
      CHECK(joined.kind == http::DeltaJoined::joined);
      CHECK(joined.head == trusted - 1);
      CHECK(joined.fromSet == std::optional{std::uint32_t{27}});
      CHECK(joined.deltas == trusted - 1 - 27);
      const auto [head, state] = stored(viaSocket);
      CHECK(head == std::optional{std::pair{trusted - 1, chain.id(trusted - 1)}});
      CHECK(state == chain.state(trusted - 1));
      CHECK(!sd::joinIsUnfinished(sharedOf(viaSocket).root()));
   }
   // A node with no set before the one that cannot be joined from: the
   // join fails with what that node says, nothing applied. (A chain whose
   // first set, at block 3, is within a change begun at block 3.)
   {
      Chain first{8, {}, {3}};
      CHECK(first.within.contains(3));
      CHECK(first.sets().contains(3));
      DeltaServer  firstServer{first.shared(), first.deltas()};
      TempDatabase none;
      const auto   why = failed(
          [&]
          {
             http::deltaJoin(sharedOf(none),
                             {.from = firstServer.address, .trustedHead = first.id(6)});
          });
      // (the node has removed nothing: it never had an older set)
      CHECK(why == firstServer.address +
                       ": this node has no delta set below block 3: its oldest is the one at "
                       "block 3, and it has removed none since it started. There is no older "
                       "set to join from here");
      CHECK(!stored(none).first.has_value());
      CHECK(stored(none).second.rows == 0);
      CHECK(!sd::joinIsUnfinished(sharedOf(none).root()));
   }

   // The node: it runs the blocks from the trusted one on, and its merges
   // go on from the schedule of the set it joined from (the two refused
   // sets left nothing in its files).
   runsOn(chain, std::move(db), trusted, 47);
}

// A join that asks for a set from before a block (the set at that block
// was refused) takes no set that is not below it: a node that does not
// heed `before` would give the refused one again, and the join would take
// it whole and ask again, for ever.
TEST_CASE("delta join: a set that is not below the block asked for is refused",
          "[deltas][delta-join][fallback][not-below]")
{
   TEST_START(logger);
   Chain          chain{30};
   const BlockNum trusted = 26;
   TempDatabase   db;
   const auto     root = sharedOf(db).root();
   // What a node gives that is asked for its newest set below block 26:
   // the set at block 23.
   std::vector<sd::Bytes> given;
   {
      sd::Join first{sharedOf(db), options(chain.id(trusted), 3)};
      given = chain.serve(first.request());
   }
   const auto setOf = [](const std::vector<sd::Bytes>& frames)
   {
      REQUIRE(!frames.empty());
      REQUIRE(frames[0].size() >= 5);
      REQUIRE(frames[0][0] == sd::frameSet);
      std::uint32_t checkpoint = 0;
      for (int i = 0; i < 4; ++i)
         checkpoint |= static_cast<std::uint32_t>(frames[0][1 + i]) << (8 * i);
      return checkpoint;
   };
   REQUIRE(setOf(given) == 23);
   for (BlockNum before : {23u, 20u})
   {
      INFO("from before block " << before);
      auto asks      = options(chain.id(trusted), 3);
      asks.setBefore = before;
      {
         sd::Join join{sharedOf(db), asks};
         CHECK(join.request().before == std::optional{before});
         // (every message of the node's answer: the first is refused)
         CHECK(refused([&] { feed(join, given, ~std::size_t{0}); }, "not below block") ==
               "the delta set is at block 23, which is not below block " + std::to_string(before) +
                   ", where a set was asked for from before: nothing of it is applied");
         CHECK(!join.withinChange().has_value());
         CHECK(!join.isMarked());
      }
      CHECK(!stored(db).first.has_value());
      // nothing was applied: no mark
      CHECK(!sd::joinIsUnfinished(root));
      // nothing of the set was taken
      holdsNothingOfASet(db);
   }
   // The node that heeds it gives an older set, and that one is taken.
   auto asks      = options(chain.id(trusted), 3);
   asks.setBefore = 23;
   sd::Join   join{sharedOf(db), asks};
   const auto frames = chain.serve(join.request());
   CHECK(setOf(frames) < 23);
   REQUIRE(feed(join, frames, ~std::size_t{0}));
   std::vector<std::string> notes;
   CHECK(join.finish(notes).head == std::optional{std::pair{trusted - 1, chain.id(trusted - 1)}});
}

// A joiner that asks for a set from before a node's oldest one is told
// the true reason: the node has removed nothing, it has no older set.
// (What a node says that did remove its older sets: test_state_deltas.cpp,
// "the merge thread".)
TEST_CASE("delta join: a node asked for a set before its oldest says it has none",
          "[deltas][delta-join][fallback][no-older]")
{
   TEST_START(logger);
   Chain chain{30};
   REQUIRE(!chain.sets().empty());
   const BlockNum oldest = chain.sets().begin()->first;
   TempDatabase   db;
   auto           asks = options(chain.id(26), 3);
   asks.setBefore      = oldest;
   sd::Join   join{sharedOf(db), asks};
   const auto frames = chain.serve(join.request());
   REQUIRE(frames.size() == 1);
   REQUIRE(!frames[0].empty());
   CHECK(frames[0][0] == sd::frameError);
   CHECK(std::string(frames[0].begin() + 1, frames[0].end()) ==
         "this node has no delta set below block " + std::to_string(oldest) +
             ": its oldest is the one at block " + std::to_string(oldest) +
             ", and it has removed none since it started. There is no older set to join from "
             "here");
}

// The same case from the file of doc/consensus/vectors, join-fallback.json:
// a joiner that is given the trusted block's id and nothing else asks
// what the file says a joiner asks, is answered with the file's
// messages, refuses the sets the file says are refused at the message
// the file says and with its words, and ends at the file's head with the
// file's state. The Rust node's joiner is run through the same file
// (rust-d9, 2026-12-10: no difference).
//
// The file is what the case above wrote on one build
// (PSIBASE_TEST_JOIN_FALLBACK_VECTOR): its messages hold the services of
// that build, so another build writes other bytes, and nothing here
// holds the two to each other.
//
// KNOWN TO FAIL, gofractally/psibase#3275: the recorded file has code rows of the form before
// code was stored compressed ("CodeByHashRow has invalid format"). It is to be written again
// by a build of this tree (PSIBASE_TEST_JOIN_FALLBACK_VECTOR, doc/consensus/vectors/README.md).
// Take this mark out in the commit that lands it: the case then passes and the mark makes it fail.
TEST_CASE("delta join: the fallback vector", "[deltas][delta-join][fallback][vector][!shouldfail]")
{
   TEST_START(logger);
   const char* path = std::getenv("PSIBASE_JOIN_FALLBACK_VECTOR");
   if (!path)
      path = PSIBASE_JOIN_FALLBACK_VECTOR;
   rapidjson::Document doc;
   {
      std::ifstream in{path, std::ios::binary};
      REQUIRE(in.good());
      std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
      doc.Parse(text.data(), text.size());
      REQUIRE(!doc.HasParseError());
   }
   const auto bytesOf = [](const rapidjson::Value& v)
   {
      const std::string_view text{v.GetString(), v.GetStringLength()};
      REQUIRE(text.size() % 2 == 0);
      // (lower-case hex, as the vectors have bytes and ids)
      bool       hex    = true;
      const auto nibble = [&](char ch) -> unsigned
      {
         hex = hex && ((ch >= '0' && ch <= '9') || (ch >= 'a' && ch <= 'f'));
         return ch <= '9' ? ch - '0' : ch - 'a' + 10;
      };
      sd::Bytes result;
      result.reserve(text.size() / 2);
      for (std::size_t i = 0; i < text.size(); i += 2)
         result.push_back(static_cast<unsigned char>(nibble(text[i]) * 16 + nibble(text[i + 1])));
      REQUIRE(hex);
      return result;
   };
   const auto idOf = [&](const rapidjson::Value& v)
   {
      const auto  bytes = bytesOf(v);
      Checksum256 id;
      REQUIRE(bytes.size() == id.size());
      std::copy(bytes.begin(), bytes.end(), id.begin());
      return id;
   };
   const auto textOf = [](const rapidjson::Value& v)
   { return std::string{v.GetString(), v.GetStringLength()}; };

   const auto  trusted = idOf(doc["trusted"]);
   const auto& steps   = doc["steps"];
   REQUIRE(steps.IsArray());
   REQUIRE(steps.Size() >= 2);
   TempDatabase            db;
   const auto              root = sharedOf(db).root();
   std::optional<BlockNum> setBefore;
   for (rapidjson::SizeType i = 0; i < steps.Size(); ++i)
   {
      INFO("step " << i);
      const auto& step        = steps[i];
      auto        joinOptions = options(trusted, 4);
      joinOptions.setBefore   = setBefore;
      sd::Join join{sharedOf(db), joinOptions};
      // What the joiner asks
      CHECK(join.request().toText() == textOf(step["request"]));
      std::vector<sd::Bytes> frames;
      for (const auto& frame : step["frames"].GetArray())
         frames.push_back(bytesOf(frame));
      // `taken`: the messages a join that ended took (it needs no more;
      // the node sends on to its head); or those before the one that is
      // refused, which is the file's message `taken` + 1
      const std::size_t taken   = step["taken"].GetUint64();
      const bool        refusal = !step["refused"].IsNull();
      if (refusal)
      {
         REQUIRE(taken < frames.size());
         REQUIRE(i + 1 < steps.Size());
      }
      else
      {
         REQUIRE(taken >= 1);
         REQUIRE(taken <= frames.size());
         REQUIRE(i + 1 == steps.Size());
      }
      for (std::size_t f = 0; f < taken; ++f)
      {
         INFO("message " << f + 1);
         const bool done = join.frame(frames[f]);
         CHECK(done == (!refusal && f + 1 == taken));
      }
      if (refusal)
      {
         const auto words = textOf(step["refused"]);
         CHECK(refused([&] { join.frame(frames[taken]); }, words) == words);
         // Nothing of the set is applied; the joiner asks next for the
         // newest set before the one it refused
         REQUIRE(join.withinChange().has_value());
         CHECK(!join.head().has_value());
         CHECK(!sd::joinIsUnfinished(root));
         CHECK(!stored(db).first.has_value());
         // Nothing of the refused set is left: no schedule, no file of
         // a delta, no merge state
         holdsNothingOfASet(db);
         setBefore = join.withinChange();
      }
      else
      {
         CHECK(sd::joinIsUnfinished(root));
         std::vector<std::string> notes;
         const auto               synced = join.finish(notes);
         CHECK(!sd::joinIsUnfinished(root));
         // What it would give a joiner that asks: the set it joined
         // from, and nothing of those it refused
         REQUIRE(synced.set.has_value());
         CHECK(keptSets(db) == std::vector<std::uint32_t>{synced.set->checkpoint});
      }
   }
   const auto [head, state] = stored(db);
   CHECK(getBlockNum(trusted) == doc["head"]["number"].GetUint() + 1);
   CHECK(head == std::optional{std::pair{BlockNum{doc["head"]["number"].GetUint()},
                                         idOf(doc["head"]["id"])}});
   // (every row of native, then of service, in key order: the database's
   // number, the length of the key, the key, the length of the value,
   // the value; the numbers as eight bytes, low byte first)
   CHECK(state.rows == doc["state"]["rows"].GetUint64());
   CHECK(state.hash == idOf(doc["state"]["sha256"]));
}

// What a joiner asks, as text
TEST_CASE("delta join: the request", "[deltas][delta-join]")
{
   using sd::Request;
   Checksum256 id{};
   id[0]  = 0xAB;
   id[31] = 0x01;
   const std::string hex = "AB" + std::string(60, '0') + "01";
   CHECK(Request{7, id, false, std::nullopt}.toText() == "{\"after\":7,\"id\":\"" + hex + "\"}");
   CHECK(Request::fromText("{\"after\":7,\"id\":\"" + hex + "\"}") ==
         Request{7, id, false, std::nullopt});
   // (hex of either case is read)
   CHECK(Request::fromText("{\"id\":\"ab" + std::string(60, '0') + "01\",\"after\":7}") ==
         Request{7, id, false, std::nullopt});
   CHECK(Request::fromText("{\"after\": 1}") == Request{});
   CHECK(Request::fromText("{\"after\":1,\"set\":true}") == Request{1, std::nullopt, true, std::nullopt});
   CHECK(Request::fromText("{\"after\":1,\"set\":true,\"before\":40,\"more\":[1]}") ==
         Request{1, std::nullopt, true, 40});
   CHECK_THROWS_WITH(Request::fromText("after 1"), "not JSON");
   CHECK_THROWS_WITH(Request::fromText("{}"), "after: not a block number");
   CHECK_THROWS_WITH(Request::fromText("{\"after\":-1}"), "after: not a block number");
   CHECK_THROWS_WITH(Request::fromText("{\"after\":4294967296}"), "after: not a block number");
   CHECK_THROWS_WITH(Request::fromText("{\"after\":7,\"id\":\"AB\"}"), "id: not a block id");
   CHECK_THROWS_WITH(Request::fromText("{\"after\":7,\"id\":5}"), "id: not a block id");
   CHECK_THROWS_WITH(Request::fromText("{\"after\":7,\"set\":true}"),
                     "set: only a joiner with no state is given a set");
   CHECK_THROWS_WITH(Request::fromText("{\"after\":1,\"before\":9}"), "before: only with set");
   CHECK_THROWS_WITH(Request::fromText("{\"after\":1,\"set\":true,\"before\":\"9\"}"),
                     "before: not a block number");
}

// The join by a set the producers attested
// (doc/consensus/delta-set-attestation.md, sections 5 and 10;
// psibase/deltaJoin.hpp, ATTESTED), as psinode makes it at its start with
// --trusted-genesis: over a socket, from a chain whose producer has a key
// and attests a set its merges made. The twin of `join`, `attested` and
// `unfinished` in rust/node/psinode/src/delta_join.rs, which the Rust
// node tests on live nodes (rust/node/psinode/live/delta_attest_live.py).
//
// Not here: the fallback from an attested set within a change of the
// producers to an older attested one. A chain that follows C9 attests no
// such set, so no chain makes the case (the Rust node has no test of it
// either); the fallback's bound and its refusals are tested on the
// --trusted-head path, which shares them (deltaFallBack).
TEST_CASE("delta join: a node joins by the set the producers attested",
          "[deltas][delta-join][attested]")
{
   TEST_START(logger);
   Chain       chain{30, {}, {}, true};
   const auto  genesis = chain.id(2);
   DeltaServer server{chain.shared(), chain.deltas()};
   const auto& address = server.address;
   const auto  with    = [&](std::optional<Checksum256> head = {})
   {
      return http::DeltaSync{.from           = address,
                             .trustedHead    = head,
                             .trustedGenesis = genesis,
                             .verifyProof    = verifyDeltaProofOn};
   };
   // Nothing was applied to the database and nothing is kept in it
   const auto untouched = [&](TempDatabase& db)
   {
      CHECK(!stored(db).first.has_value());
      auto shared = sharedOf(db);
      CHECK(!sd::joinIsUnfinished(shared.root()));
      CHECK(!delta_proof::kept(shared).has_value());
      holdsNothingOfASet(db);
   };
   const auto proofTarget = std::string(http::deltaSetProofTarget);
   const auto scratchOf   = [](const std::filesystem::path& root)
   { return root / "join-unfinished.proof-check"; };

   // Without the address of a node there is nothing to hold to it.
   {
      TempDatabase db;
      CHECK(failed([&] { http::deltaJoin(sharedOf(db), {.trustedGenesis = genesis}); })
                .starts_with("trusted-head or trusted-genesis is given without delta-sync-from"));
   }
   // Nothing is attested yet: the node has no proof. With the first block
   // alone the start is refused; with a trusted block as well the join is
   // the one of --trusted-head, and says that it is unattested.
   {
      CHECK(!http::deltaHttpGet(address, adminHost, proofTarget + "newest").has_value());
      TempDatabase db;
      CHECK(failed([&] { http::deltaJoin(sharedOf(db), with()); }) ==
            address +
                ": the node has no attested delta set it can prove from the chain's first block "
                "(none is attested yet; or it joined by --trusted-head; or it joined by an "
                "attested set and no later set is proven yet). Nothing was applied. With "
                "--trusted-head the node's newest set before that block is taken, unattested");
      untouched(db);
      Logged     logged;
      const auto joined = http::deltaJoin(sharedOf(db), with(chain.id(26)));
      CHECK(joined.kind == http::DeltaJoined::joined);
      CHECK(joined.head == 25);
      CHECK(joined.fromSet.has_value());
      CHECK(logged.count("has no attested delta set it can prove: trusted-head is used") == 1);
      CHECK(logged.count("UNATTESTED: the set is that node's word") == 1);
      CHECK(logged.count("ATTESTED: the delta set at block") == 0);
      CHECK(stored(db) ==
            std::pair{std::optional{std::pair{BlockNum{25}, chain.id(25)}}, chain.state(25)});
      // (it kept no proof: it joined by none)
      auto shared = sharedOf(db);
      CHECK(!delta_proof::kept(shared).has_value());
   }

   // The producer attests its set at block 27, and the block that
   // reveals it is proven.
   const std::uint32_t checkpoint = 27;
   const auto          proof      = chain.attest(checkpoint);
   const auto          id         = chain.setId(checkpoint);
   const BlockNum      reveal     = proof.reveal.reveal;
   REQUIRE(proof.reveal.through == checkpoint);
   REQUIRE(proof.reveal.id == id);
   INFO("the set at block " << checkpoint << " is revealed in block " << reveal);
   // (the tail has two block deltas at least: a join can stop inside it)
   REQUIRE(reveal >= checkpoint + 3);
   // (its producer signed with a key: a proof can be forged)
   REQUIRE(!proof.reveal.proof.empty());
   REQUIRE(delta_proof::forged(proof, "bad-signature") != proof);
   REQUIRE(delta_proof::forged(proof, "other-set") != proof);
   // The chain goes on: the join ends before the revealing block wherever
   // the node's head is.
   chain.extend(chain.headNum() + 3);
   CHECK(http::deltaHttpGet(address, adminHost, proofTarget + "newest") ==
         std::optional{psio::to_pssz(proof)});
   const auto joinedState = std::pair{std::optional{std::pair{reveal - 1, chain.id(reveal - 1)}},
                                      chain.state(reveal - 1)};

   // An empty database: the proof, then the set it names and the block
   // deltas up to the block before the revealing block.
   TempDatabase db;
   {
      Logged     logged;
      const auto joined = http::deltaJoin(sharedOf(db), with());
      CHECK(joined.kind == http::DeltaJoined::joined);
      CHECK(joined.head == reveal - 1);
      CHECK(joined.fromSet == std::optional<std::uint32_t>{checkpoint});
      CHECK(joined.deltas == reveal - 1 - checkpoint);
      CHECK(logged.count("Delta join: ATTESTED: the delta set at block " +
                         std::to_string(checkpoint) + " is " + sd::hexOf(id) + "; block " +
                         std::to_string(reveal) + " " + sd::hexOf(chain.id(reveal)) +
                         " names it and is irreversible (proven at block ") == 1);
      CHECK(logged.count(" changes of the producers from the chain's first block " +
                         sd::hexOf(genesis) + ")") == 1);
      CHECK(logged.count("Delta join: an empty database; to block " + std::to_string(reveal - 1) +
                         " by the attested delta set and the block deltas after it, from " +
                         address) == 1);
      CHECK(logged.count("UNATTESTED") == 0);
   }
   CHECK(stored(db) == joinedState);
   {
      auto shared = sharedOf(db);
      CHECK(!sd::joinIsUnfinished(shared.root()));
      CHECK(!std::filesystem::exists(scratchOf(shared.root())));
      // It keeps the proof it joined by. It gives none on yet: it has no
      // block after the set's checkpoint (psibase/deltaProof.hpp, build).
      CHECK(delta_proof::kept(shared) == std::optional{proof});
      CHECK(!delta_proof::build(shared).has_value());
   }
   // A database with a state: the first block alone takes nothing, and
   // with a trusted block as well it is as with that alone.
   {
      Logged logged;
      CHECK(http::deltaJoin(sharedOf(db), with()).kind == http::DeltaJoined::hasState);
      CHECK(logged.count("Delta join: the database has a state: an attested delta set is for an "
                         "empty database. It catches up by running blocks") == 1);
      CHECK(http::deltaJoin(sharedOf(db), with(chain.id(reveal))).kind ==
            http::DeltaJoined::atTrusted);
      CHECK(stored(db) == joinedState);
   }

   // A proof that is given and fails its check refuses the start, also
   // when a trusted block is given: nothing is applied and nothing kept.
   {
      TempDatabase other;
      auto         options   = with();
      options.trustedGenesis = chain.id(3);
      for (bool withHead : {false, true})
      {
         INFO("another first block" << (withHead ? ", and a trusted block" : ""));
         if (withHead)
            options.trustedHead = chain.id(reveal);
         const auto why = failed([&] { http::deltaJoin(sharedOf(other), options); });
         INFO(why);
         CHECK(why.starts_with(address + ": the proof of the attested delta set is refused: the "
                                         "proof begins at block 2 "));
         CHECK(why.find(", not at the chain's first block ") != std::string::npos);
         CHECK(why.ends_with(". Nothing was applied"));
         untouched(other);
      }
   }
   for (const char* how : {"bad-signature", "other-set"})
   {
      INFO("the node gives a proof that is forged: " << how);
      TempDatabase other;
      ::setenv("PSINODE_TEST_DELTA_PROOF", how, 1);
      const auto why = failed([&] { http::deltaJoin(sharedOf(other), with()); });
      ::unsetenv("PSINODE_TEST_DELTA_PROOF");
      INFO(why);
      CHECK(why.starts_with(address + ": the proof of the attested delta set is refused: "));
      CHECK(why.find("the signature of block ") != std::string::npos);
      CHECK(why.ends_with(". Nothing was applied"));
      untouched(other);
   }
   // (bytes that are no proof)
   {
      TempDatabase other;
      ::setenv("PSINODE_TEST_DELTA_PROOF", "nothing", 1);
      const auto same = http::deltaHttpGet(address, adminHost, proofTarget + "newest");
      ::unsetenv("PSINODE_TEST_DELTA_PROOF");
      CHECK(same == std::optional{psio::to_pssz(proof)});
      // whoever gives the first block gives the check
      CHECK(failed(
                [&]
                {
                   http::deltaJoin(sharedOf(other), {.from = address, .trustedGenesis = genesis});
                }) ==
            address +
                ": the proof of the attested delta set is refused: trusted-genesis is given "
                "and nothing to check a proof with. Nothing was applied");
      untouched(other);
   }

   // A join from the attested set that stopped inside the tail: the
   // database has a state and the mark. `kept`: it began as a join by the
   // proof does (the proof is kept before anything is asked for).
   const auto begun = [&](TempDatabase& part, bool kept)
   {
      {
         auto shared = sharedOf(part);
         if (kept)
            delta_proof::keepAlone(shared, proof);
      }
      sd::JoinOptions asks{.fromSet = true, .trustedHead = chain.id(reveal), .batch = {1, 8 << 20}};
      // (the same set either way: the newest below the block after it)
      if (kept)
         asks.attested = std::pair{BlockNum{checkpoint}, id};
      else
         asks.setBefore = checkpoint + 1;
      sd::Join    join{sharedOf(part), asks};
      const auto  frames = chain.serve(join.request());
      std::size_t groups = 0;
      for (const auto& frame : frames)
      {
         const bool done = join.frame(frame,
                                      [&](const sd::Progress& event)
                                      {
                                         if (event.kind == sd::Progress::group)
                                            ++groups;
                                      });
         REQUIRE(!done);
         if (groups == 1)
            break;
      }
      REQUIRE(groups == 1);
   };
   // It is continued from the proof it kept, which is checked again from
   // the first block the options name now.
   TempDatabase part;
   {
      begun(part, true);
      const auto root = sharedOf(part).root();
      REQUIRE(sd::joinIsUnfinished(root));
      const auto at = stored(part);
      REQUIRE(at.first.has_value());
      CHECK(at.first->first == checkpoint + 1);
      // Of another chain, as the options say: refused, and nothing more
      // is applied to it
      auto options           = with();
      options.trustedGenesis = chain.id(3);
      const auto why         = failed([&] { http::deltaJoin(sharedOf(part), options); });
      INFO(why);
      CHECK(why.starts_with(std::string(http::joinUnfinishedOther) + ": the proof begins at "
                                                                     "block 2 "));
      CHECK(why.ends_with(". Nothing was applied"));
      CHECK(stored(part) == at);
      CHECK(sd::joinIsUnfinished(root));
      CHECK(!std::filesystem::exists(scratchOf(root)));
      // Of this chain: continued, by the block deltas after its head
      Logged     logged;
      const auto joined = http::deltaJoin(sharedOf(part), with());
      CHECK(joined.kind == http::DeltaJoined::joined);
      CHECK(joined.head == reveal - 1);
      CHECK(!joined.fromSet.has_value());
      CHECK(joined.deltas == reveal - 1 - (checkpoint + 1));
      CHECK(logged.count("Delta join: this database holds a join that did not finish: it is "
                         "continued. ATTESTED: the delta set at block " +
                         std::to_string(checkpoint) + " is " + sd::hexOf(id) + "; block " +
                         std::to_string(reveal) + " " + sd::hexOf(chain.id(reveal)) +
                         " names it (the proof the join began with, checked again from the "
                         "chain's first block " +
                         sd::hexOf(genesis) + ")") == 1);
      CHECK(!sd::joinIsUnfinished(root));
      CHECK(!std::filesystem::exists(scratchOf(root)));
      CHECK(stored(part) == joinedState);
      auto shared = sharedOf(part);
      CHECK(delta_proof::kept(shared) == std::optional{proof});
   }
   // A joiner keeps one proof, the one it was given last. A database
   // that holds the proof of a join which applied nothing, of a set
   // further on, joins from a node whose newest proof is older: it keeps
   // that one alone. (The proof it held is made here of the chain's one
   // proof, its record under a later block: no node of this chain has a
   // newer one to give.)
   auto further = proof;
   further.reveal.reveal += 50;
   further.changes.push_back(further.changes.back());
   const auto heldBefore = [&](TempDatabase& joiner)
   {
      auto shared = sharedOf(joiner);
      delta_proof::keep(shared, further);
      REQUIRE(delta_proof::kept(shared) == std::optional{further});
   };
   {
      TempDatabase again;
      heldBefore(again);
      const auto joined = http::deltaJoin(sharedOf(again), with());
      CHECK(joined.kind == http::DeltaJoined::joined);
      CHECK(joined.head == reveal - 1);
      CHECK(stored(again) == joinedState);
      auto shared = sharedOf(again);
      CHECK(delta_proof::kept(shared) == std::optional{proof});
   }
   // And such a join that stopped inside the tail is continued: what it
   // reads back and checks again is the record and the headers of the
   // one proof it was given last.
   {
      TempDatabase again;
      heldBefore(again);
      begun(again, true);
      const auto root = sharedOf(again).root();
      REQUIRE(sd::joinIsUnfinished(root));
      {
         auto shared = sharedOf(again);
         CHECK(delta_proof::kept(shared) == std::optional{proof});
      }
      Logged     logged;
      const auto joined = http::deltaJoin(sharedOf(again), with());
      CHECK(joined.kind == http::DeltaJoined::joined);
      CHECK(joined.head == reveal - 1);
      CHECK(logged.count("Delta join: this database holds a join that did not finish: it is "
                         "continued. ATTESTED: the delta set at block " +
                         std::to_string(checkpoint) + " is " + sd::hexOf(id) + "; block " +
                         std::to_string(reveal) + " " + sd::hexOf(chain.id(reveal)) +
                         " names it (the proof the join began with, checked again from the "
                         "chain's first block " +
                         sd::hexOf(genesis) + ")") == 1);
      CHECK(!sd::joinIsUnfinished(root));
      CHECK(stored(again) == joinedState);
      auto shared = sharedOf(again);
      CHECK(delta_proof::kept(shared) == std::optional{proof});
   }
   // One that kept no proof was begun with a trusted block, and is
   // continued with it only.
   {
      TempDatabase byHead;
      begun(byHead, false);
      const auto root = sharedOf(byHead).root();
      REQUIRE(sd::joinIsUnfinished(root));
      const auto at = stored(byHead);
      CHECK(failed([&] { http::deltaJoin(sharedOf(byHead), with()); }) ==
            "this database holds a join by deltas that did not finish, begun with --trusted-head "
            "and not from an attested set: give the --trusted-head again to continue it");
      CHECK(stored(byHead) == at);
      CHECK(sd::joinIsUnfinished(root));
      const auto joined = http::deltaJoin(sharedOf(byHead), with(chain.id(reveal)));
      CHECK(joined.kind == http::DeltaJoined::joined);
      CHECK(joined.head == reveal - 1);
      CHECK(!sd::joinIsUnfinished(root));
      CHECK(stored(byHead) == joinedState);
   }

   // The databases that joined are those of nodes: each runs the
   // revealing block and what follows, from the producer, and merges on.
   runsOn(chain, std::move(db), reveal, chain.headNum() + 6);
   runsOn(chain, std::move(part), reveal, chain.headNum() + 6);
}
