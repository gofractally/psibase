// What a producer keeps across a restart (ConsensusRecord.hpp), and that it
// honours it: a producer votes, prepares, commits or announces a view, is
// destroyed and created again from its database and its record file, and is
// then offered the choice that conflicts with what it signed.

#include <psibase/ConsensusRecord.hpp>
#include <psibase/bft.hpp>
#include <psibase/cft.hpp>

#include <psibase/log.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>

#include <boost/asio/io_context.hpp>

#include <filesystem>
#include <fstream>

#include <catch2/catch_all.hpp>

#include "test_util.hpp"

using namespace psibase::net;
using namespace psibase;
using namespace psibase::test;
using namespace std::literals::chrono_literals;

using node_type = node<null_link, mock_routing, any_consensus, ForkDb>;

namespace
{
   // Producer "a" with a record file, and a second node ("main", which is
   // not a producer) through which the test sends it the messages of the
   // other producers.
   template <typename C>
   struct RestartNode
   {
      explicit RestartNode(const std::vector<std::string_view>& producers,
                           std::filesystem::path                recordFile = {})
      {
         std::filesystem::create_directories(dir.path);
         record = recordFile.empty() ? dir.path / "consensus-record" : recordFile;
         nodes.nodes.push_back(std::make_unique<TestNode<node_type>>(
             ctx, AccountNumber{"a"}, std::make_shared<CompoundProver>(), TempDatabase{}, record));
         nodes.add(AccountNumber{"main"});
         nodes.connect_all();
         boot<C>(nodes[0], producers);
         runFor(ctx, 1s);
      }
      // Destroys the node as a kill does: everything it had in memory is
      // gone; its record file remains, and its database unless the test
      // says that it was lost too. Then starts it again, under the same
      // name or another.
      void restart(bool             sameDatabase = true,
                   bool             reconnect    = true,
                   std::string_view name         = "a")
      {
         disconnect();
         // The node shares the io_context with the test, unlike a process
         // that is killed: a timer that is still waiting when the object
         // goes would run its handler on the destroyed object. Cancel them
         // and let the handlers run now. Nothing here is written anywhere.
         nodes[0].async_shutdown();
         nodes[0].consensus().cancel();
         ctx.poll();
         ctx.restart();
         TempDatabase db = sameDatabase ? nodes.nodes[0]->db : TempDatabase{};
         nodes.nodes[0].reset();
         nodes.nodes[0] = std::make_unique<TestNode<node_type>>(
             ctx, AccountNumber{name}, std::make_shared<CompoundProver>(), std::move(db), record);
         if (reconnect)
            connect();
      }
      void disconnect()
      {
         NodeSet<node_type>::adjust_connection(nodes[0], nodes[1], false, {});
         ctx.poll();
         ctx.restart();
      }
      void connect()
      {
         NodeSet<node_type>::adjust_connection(nodes[0], nodes[1], true, {});
         ctx.poll();
         ctx.restart();
      }
      void send(auto&& message)
      {
         nodes[1].sendto(nodes[0].producer_name(), message);
         ctx.poll();
         ctx.restart();
      }
      void       send(TestBlock& message) { send(message.block); }
      node_type& a() { return nodes[0]; }
      auto       head() { return nodes[0].chain().get_head_state()->info; }
      auto       headState() { return nodes.nodes[0]->head(); }
      // Whether the node itself has signed a prepare / a commit for the block
      bool prepared(const Checksum256& id)
      {
         auto pos = a().confirmations.find(id);
         return pos != a().confirmations.end() &&
                std::ranges::any_of(pos->second.prepares, [&](const auto& msg)
                                    { return msg.data->producer().unpack() == a().producer_name(); });
      }
      bool committed(const Checksum256& id)
      {
         auto pos = a().confirmations.find(id);
         return pos != a().confirmations.end() &&
                std::ranges::any_of(pos->second.commits, [&](const auto& msg)
                                    { return msg.data->producer().unpack() == a().producer_name(); });
      }

      boost::asio::io_context ctx;
      TempDir                 dir{"psibase-consensus-record"};
      std::filesystem::path   record;
      NodeSet<node_type>      nodes{ctx};
   };

   std::string hex(const std::vector<char>& data)
   {
      return psio::to_hex(std::span<const char>{data.data(), data.size()});
   }
}  // namespace

// The bytes of the file. rust/psinode/src/consensus_record.rs has the same
// record and the same bytes in its test: either node continues a directory
// of the other.
TEST_CASE("consensus record format", "[record]")
{
   ConsensusRecord cft{.producer = AccountNumber{"alice"},
                       .term     = 7,
                       .votedFor = AccountNumber{"bob"}};
   ConsensusRecord bft{.producer = AccountNumber{"bob"}, .term = 0x01020304};
   bft.bestConfirm.term     = 9;
   bft.bestConfirm.blockNum = 0x11121314;
   bft.bestConfirm.id.fill(0xab);
   bft.bestPrepared.term     = 8;
   bft.bestPrepared.blockNum = 0x21222324;
   bft.bestPrepared.id.fill(0xcd);
   bft.prepares     = {{AccountNumber{"alice"}, {'\x01', '\x02', '\x03'}}, {AccountNumber{"bob"}, {}}};
   bft.nextPrepares = {{{AccountNumber{"carol"}, {'\xff'}}}};
   std::vector<ConsensusRecord> records{cft, bft};

   auto bytes = ConsensusRecordStore::encode(records);
   INFO(hex(bytes));
   CHECK(ConsensusRecordStore::decode(bytes) == records);
   CHECK(hex(bytes) ==
         "70736962636F6E73"  // "psibcons"
         "01000000"  // version
         "02010000"  // size of the payload
         "02000000"  // two records
         "00B82A1B83AEDF04"  // alice: term 7, voted for bob, nothing else
         "07000000"
         "0029A41B0B345E05"
         "00000000000000000000000000000000000000000000000000000000000000000000000000000000"  // bestConfirm
         "00000000000000000000000000000000000000000000000000000000000000000000000000000000"  // bestPrepared
         "00000000"  // no prepares
         "00"  // no nextPrepares
         "0029A41B0B345E05"  // bob: term 0x01020304, no vote
         "04030201"
         "0000000000000000"
         "0900000014131211ABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABAB"  // bestConfirm
         "0800000024232221CDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCD"  // bestPrepared
         "02000000"  // two prepares
         "00B82A1B83AEDF0403000000010203"
         "0029A41B0B345E0500000000"
         "01"  // nextPrepares
         "01000000"
         "0023359CC3B7A80501000000FF"
         // sha256 of the payload
         "A0F16E5B9CA201DDBF4127CFFAD7EC068056321FEE06D881AED3B91FD7AFC5F2");

   // Anything that is not exactly a record file is refused
   for (std::size_t i = 0; i < bytes.size(); ++i)
   {
      auto changed = bytes;
      changed[i] ^= 1;
      CHECK_THROWS(ConsensusRecordStore::decode(changed));
   }
   for (std::size_t n = 0; n < bytes.size(); ++n)
   {
      CHECK_THROWS(ConsensusRecordStore::decode(std::span{bytes.data(), n}));
   }
   bytes.push_back(0);
   CHECK_THROWS(ConsensusRecordStore::decode(bytes));
}

TEST_CASE("consensus record store", "[record]")
{
   TempDir dir{"psibase-consensus-record"};
   std::filesystem::create_directories(dir.path);
   auto            file = dir.path / "consensus-record";
   ConsensusRecord alice{.producer = AccountNumber{"alice"}, .term = 3};
   ConsensusRecord bob{.producer = AccountNumber{"bob"}, .term = 4, .votedFor = AccountNumber{"alice"}};
   {
      ConsensusRecordStore store{file};
      CHECK(store.records().empty());
      CHECK(store.find(alice.producer) == nullptr);
      store.store(alice);
      store.store(bob);
      alice.term = 5;
      store.store(alice);
      CHECK(store.writes() == 3);
      CHECK(!std::filesystem::exists(dir.path / "consensus-record.tmp"));
   }
   {
      ConsensusRecordStore store{file};
      REQUIRE(store.find(alice.producer));
      CHECK(*store.find(alice.producer) == alice);
      REQUIRE(store.find(bob.producer));
      CHECK(*store.find(bob.producer) == bob);
      CHECK(store.find(AccountNumber{"carol"}) == nullptr);
   }
   // A file that cannot be read back is not an empty record
   {
      std::ofstream out(file, std::ios::binary | std::ios::trunc);
      out << "psibcons";
   }
   CHECK_THROWS(ConsensusRecordStore{file});
   // A record that cannot be written is reported
   ConsensusRecordStore nowhere{dir.path / "missing" / "consensus-record"};
   CHECK_THROWS(nowhere.store(alice));
   CHECK(nowhere.find(alice.producer) == nullptr);
}

// ---------------------------------------------------------------------
// CFT
// ---------------------------------------------------------------------

TEST_CASE("cft: a vote is kept across a restart", "[cft][record]")
{
   TEST_START(logger);
   RestartNode<CftConsensus> node({"a", "b", "c"});
   AccountNumber             b{"b"}, c{"c"};

   auto head    = node.head();
   auto request = [&](std::string_view candidate, TermNum term)
   {
      return RequestVoteRequest{term, AccountNumber{candidate}, head.header.blockNum,
                                head.header.term, Claim{}};
   };
   node.send(request("b", 5));
   REQUIRE(node.a().current_term == 5);
   REQUIRE(node.a().voted_for == b);

   node.restart();
   CHECK(node.a().current_term == 5);
   CHECK(node.a().voted_for == b);
   // The other candidate of the same term does not get a second vote
   node.send(request("c", 5));
   CHECK(node.a().current_term == 5);
   CHECK(node.a().voted_for == b);

   // A later term is a new vote, and is kept like the first
   node.send(request("c", 6));
   CHECK(node.a().current_term == 6);
   CHECK(node.a().voted_for == c);
   node.restart();
   CHECK(node.a().current_term == 6);
   CHECK(node.a().voted_for == c);
   node.send(request("b", 6));
   CHECK(node.a().voted_for == c);
}

TEST_CASE("cft: a candidate's vote for itself is kept across a restart", "[cft][record]")
{
   TEST_START(logger);
   RestartNode<CftConsensus> node({"a", "b", "c"});
   AccountNumber             a{"a"};

   auto head = node.head();
   // Nobody answers, so the node asks for votes when its timer expires
   node.disconnect();
   runFor(node.ctx, 7s);
   auto term = node.a().current_term;
   REQUIRE(term > head.header.term);
   REQUIRE(node.a().voted_for == a);

   node.restart();
   CHECK(node.a().current_term == term);
   CHECK(node.a().voted_for == a);
   // It has voted for itself in this term: not for b as well
   node.send(RequestVoteRequest{term, AccountNumber{"b"}, head.header.blockNum, head.header.term,
                                Claim{}});
   CHECK(node.a().current_term == term);
   CHECK(node.a().voted_for == a);
}

// The record is that of a producer name. A node that runs under another
// name does not take it over, and finds it again under the first name.
TEST_CASE("cft: the record belongs to the producer name", "[cft][record]")
{
   TEST_START(logger);
   RestartNode<CftConsensus> node({"a", "b", "c"});
   AccountNumber             b{"b"};

   auto head = node.head();
   node.send(RequestVoteRequest{5, b, head.header.blockNum, head.header.term, Claim{}});
   REQUIRE(node.a().voted_for == b);

   // Under another name it has made no promise, and no record: on a chain
   // that exists it signs nothing at first
   node.restart(true, true, "c");
   CHECK(node.a().producer_name() == AccountNumber{"c"});
   CHECK(node.a().current_term == head.header.term);
   CHECK(node.a().voted_for == AccountNumber{});
   CHECK(!!node.a()._abstain_until);
   node.send(RequestVoteRequest{6, AccountNumber{"a"}, head.header.blockNum, head.header.term,
                                Claim{}});
   CHECK(!node.a()._saved_record);
   {
      ConsensusRecordStore store{node.record};
      CHECK(store.find(AccountNumber{"c"}) == nullptr);
   }
   // Later it does, and what it then votes as "c" is the record of "c"
   node.disconnect();
   runFor(node.ctx, 31s);
   node.connect();
   auto term = node.a().current_term + 10;
   node.send(RequestVoteRequest{term, AccountNumber{"a"}, head.header.blockNum, head.header.term,
                                Claim{}});
   CHECK(node.a().current_term == term);
   CHECK(node.a().voted_for == AccountNumber{"a"});
   REQUIRE(node.a()._saved_record);
   CHECK(node.a()._saved_record->term == term);
   CHECK(node.a()._saved_record->votedFor == AccountNumber{"a"});

   // and the record of "a" is as "a" left it
   node.restart(true, true, "a");
   CHECK(node.a().current_term == 5);
   CHECK(node.a().voted_for == b);

   ConsensusRecordStore store{node.record};
   CHECK(store.records().size() == 2);
}

// A producer that cannot record its vote does not vote.
TEST_CASE("cft: no vote without a record of it", "[cft][record]")
{
   TEST_START(logger);
   TempDir dir{"psibase-consensus-record"};
   // The directory of the file does not exist: every write fails
   RestartNode<CftConsensus> node({"a", "b", "c"}, dir.path / "missing" / "consensus-record");

   auto head = node.head();
   node.send(RequestVoteRequest{5, AccountNumber{"b"}, head.header.blockNum, head.header.term,
                                Claim{}});
   CHECK(!node.a()._saved_record);
   CHECK(!std::filesystem::exists(node.record));
}

// Nor does it ask for votes or lead: a sole producer, which needs nobody's
// vote but its own, produces nothing.
TEST_CASE("cft: no leader without a record of its vote", "[cft][record]")
{
   TEST_START(logger);
   TempDir dir{"psibase-consensus-record"};
   RestartNode<CftConsensus> node({"a"}, dir.path / "missing" / "consensus-record");
   auto                      head = node.head();
   runFor(node.ctx, 20s);
   CHECK(node.a().chain().getBlockContext() == nullptr);
   CHECK(node.head().blockId == head.blockId);

   // With a record it leads at once
   RestartNode<CftConsensus> other({"a"});
   runFor(other.ctx, 3s);
   CHECK(other.head().header.blockNum > head.header.blockNum);
   CHECK(other.a()._saved_record);
}

// ---------------------------------------------------------------------
// BFT
// ---------------------------------------------------------------------

namespace
{
   struct BftRestart : RestartNode<BftConsensus>
   {
      BftRestart() : RestartNode<BftConsensus>({"a", "b", "c", "d"}) {}
      // The view changes of two other producers bring the node to their
      // view; with its own that is a quorum, and the view is ready.
      void enterView(TermNum view)
      {
         send(makeViewChange("b", view));
         send(makeViewChange("c", view));
      }
   };
}  // namespace

TEST_CASE("bft: a prepared block is kept across a restart", "[bft][record]")
{
   TEST_START(logger);
   BftRestart node;

   auto block1 = makeBlock(node.headState(), "b", 5);
   auto block2 = makeSibling(block1);
   node.enterView(5);
   node.send(block1);
   REQUIRE(node.prepared(block1.id()));

   node.restart();
   CHECK(node.a().current_term == 5);
   CHECK(orderToXid(node.a().best_confirm).id() == block1.id());
   // The leader's other block at the same height in the same view
   node.enterView(5);
   node.send(block2);
   CHECK(!node.prepared(block2.id()));
   // Not even when the three others have prepared it
   node.send(makePrepare(block2, "b"));
   node.send(makePrepare(block2, "c"));
   node.send(makePrepare(block2, "d"));
   CHECK(!node.prepared(block2.id()));
   CHECK(!node.committed(block2.id()));
}

TEST_CASE("bft: a committed block is kept across a restart", "[bft][record]")
{
   TEST_START(logger);
   BftRestart node;

   auto block1 = makeBlock(node.headState(), "b", 5);
   auto block2 = makeSibling(block1);
   node.enterView(5);
   node.send(block1);
   node.send(makePrepare(block1, "b"));
   node.send(makePrepare(block1, "c"));
   REQUIRE(node.committed(block1.id()));

   node.restart();
   CHECK(orderToXid(node.a().best_confirm).id() == block1.id());
   CHECK(orderToXid(node.a().best_prepared).id() == block1.id());
   // A producer that committed a block has seen it prepared by a quorum.
   // Its view changes say so, with the prepares: without them the next
   // view could start below a block that is committed.
   auto* state = node.a().chain().get_state(block1.id());
   REQUIRE(state != nullptr);
   auto viewChange = node.a().make_view_change();
   CHECK(viewChange.best_prepared == block1.id());
   CHECK(viewChange.best_prepared_term == 5);
   CHECK(viewChange.prepares.size() == 3);
   CHECK_NOTHROW(node.a().template verifyMsig<PrepareMessage>(
       state->getProdsAuthRevision(), state->blockId(), viewChange.prepares, *state->producers));

   // And it commits no block that conflicts with it in the same view
   node.enterView(5);
   node.send(block2);
   node.send(makePrepare(block2, "b"));
   node.send(makePrepare(block2, "c"));
   node.send(makePrepare(block2, "d"));
   CHECK(!node.prepared(block2.id()));
   CHECK(!node.committed(block2.id()));
}

TEST_CASE("bft: an announced view is kept across a restart", "[bft][record]")
{
   TEST_START(logger);
   BftRestart node;

   auto block1 = makeBlock(node.headState(), "b", 5);
   node.enterView(7);
   REQUIRE(node.a().current_term == 7);

   // Alone it knows its view from its record only. (Connected, the other
   // nodes would send it the view changes they hold, its own among them.)
   node.restart(true, false);
   CHECK(node.a().current_term == 7);
   {
      ConsensusRecordStore store{node.record};
      REQUIRE(store.find(AccountNumber{"a"}));
      CHECK(store.find(AccountNumber{"a"})->term == 7);
   }
   node.connect();
   // A block of a view that it left, with view changes for that view
   node.enterView(5);
   node.send(block1);
   CHECK(node.a().current_term == 7);
   CHECK(!node.prepared(block1.id()));
}

// The database can be behind the record: a loss of power with a database
// that does not sync, a restored backup. The node then has a record of
// blocks it does not have.
TEST_CASE("bft: a leader whose database lost its block does not lead the view again",
          "[bft][record]")
{
   TEST_START(logger);
   BftRestart node;

   // "a" is the leader of view 4
   node.enterView(4);
   REQUIRE(node.a().chain().getBlockContext() != nullptr);
   // Nobody else sees the block it produces
   node.disconnect();
   runFor(node.ctx, 1s);
   auto produced = node.head();
   REQUIRE(produced.header.producer == AccountNumber{"a"});
   REQUIRE(produced.header.term == 4);
   REQUIRE(node.prepared(produced.blockId));

   node.restart(false);
   // It has the chain again (from the other node), without its block
   REQUIRE(node.a().chain().get_state(produced.blockId) == nullptr);
   REQUIRE(node.head().header.blockNum == produced.header.blockNum - 1);
   CHECK(node.a().current_term == 4);
   CHECK(orderToXid(node.a().best_confirm).id() == produced.blockId);
   node.enterView(4);
   // A second block of view 4 at that height would conflict with the one
   // it signed
   CHECK(node.a().chain().getBlockContext() == nullptr);
   runFor(node.ctx, 2s);
   CHECK(node.head().header.blockNum == produced.header.blockNum - 1);
}

TEST_CASE("bft: a view change names a prepared block that the database lost", "[bft][record]")
{
   TEST_START(logger);
   BftRestart node;

   auto block1 = makeBlock(node.headState(), "b", 5);
   node.enterView(5);
   node.send(block1);
   node.send(makePrepare(block1, "b"));
   node.send(makePrepare(block1, "c"));
   REQUIRE(node.committed(block1.id()));

   // An empty database, and nobody to get the chain from
   node.restart(false, false);
   REQUIRE(node.a().chain().get_state(block1.id()) == nullptr);
   auto viewChange = node.a().make_view_change();
   CHECK(viewChange.term == 5);
   CHECK(viewChange.best_prepared == block1.id());
   CHECK(viewChange.best_prepared_term == 5);
}

// A record that is missing on a chain that exists: the producer cannot
// know what it signed. It signs nothing at first.
TEST_CASE("bft: a producer whose record is lost signs nothing at first", "[bft][record]")
{
   TEST_START(logger);
   BftRestart node;

   auto block1 = makeBlock(node.headState(), "b", 5);
   auto block2 = makeSibling(block1);
   node.enterView(5);
   node.send(block1);
   REQUIRE(node.prepared(block1.id()));

   std::filesystem::remove(node.record);
   node.restart();
   REQUIRE(!!node.a()._abstain_until);
   CHECK(orderToXid(node.a().best_confirm).id() == Checksum256{});
   // The block that conflicts with the one it prepared, which it no
   // longer knows about
   node.enterView(5);
   node.send(block2);
   CHECK(node.head().blockId == block2.id());
   CHECK(!node.prepared(block2.id()));
   CHECK(!std::filesystem::exists(node.record));

   // After the wait it takes part again, in a later view
   node.disconnect();
   runFor(node.ctx, 31s);
   node.connect();
   auto block3 = makeBlock(node.headState(), "b", 9);
   node.enterView(9);
   node.send(block3);
   CHECK(node.prepared(block3.id()));
   CHECK(std::filesystem::exists(node.record));
}

// A producer that cannot record what it signs does not sign.
TEST_CASE("bft: no prepare without a record of it", "[bft][record]")
{
   TEST_START(logger);
   TempDir dir{"psibase-consensus-record"};
   RestartNode<BftConsensus> node({"a", "b", "c", "d"},
                                  dir.path / "missing" / "consensus-record");

   auto block1 = makeBlock(node.headState(), "b", 5);
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(block1);
   CHECK(node.head().blockId == block1.id());
   CHECK(!node.prepared(block1.id()));
   CHECK(!node.a()._saved_record);
}

// Writes happen when a promise is made, not otherwise.
TEST_CASE("bft: the record is written once for each decision", "[bft][record]")
{
   TEST_START(logger);
   BftRestart node;

   auto& store  = *node.a()._consensus_record;
   auto  block1 = makeBlock(node.headState(), "b", 5);
   auto  block2 = makeBlock(block1, "b", 5);
   auto  writes = store.writes();
   node.enterView(5);
   // the view change
   CHECK(store.writes() == writes + 1);
   node.send(block1);
   // the prepare
   CHECK(store.writes() == writes + 2);
   node.send(makePrepare(block1, "b"));
   CHECK(store.writes() == writes + 2);
   node.send(makePrepare(block1, "c"));
   // the commit (the block is prepared by a quorum)
   CHECK(store.writes() == writes + 3);
   node.send(makePrepare(block1, "d"));
   node.send(makeCommit(block1, "b"));
   node.send(makeCommit(block1, "c"));
   node.send(makeCommit(block1, "d"));
   // what the others sign changes nothing that this producer promised
   CHECK(store.writes() == writes + 3);
   node.send(block2);
   CHECK(store.writes() == writes + 4);
}
