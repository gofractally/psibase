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
      // A third node that has the chain as it is now and learns nothing
      // more: what a node that lost its database can sync from without
      // getting back the blocks it lost.
      void addSpare()
      {
         nodes.add(AccountNumber{"spare"});
         NodeSet<node_type>::adjust_connection(nodes[1], nodes[2], true, {});
         ctx.poll();
         ctx.restart();
         NodeSet<node_type>::adjust_connection(nodes[1], nodes[2], false, {});
         ctx.poll();
         ctx.restart();
      }
      void connectSpare()
      {
         NodeSet<node_type>::adjust_connection(nodes[0], nodes[2], true, {});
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

   Checksum256 chain;
   chain.fill(0xee);
   auto payload = ConsensusRecordStore::encode(chain, records);
   INFO(hex(payload));
   CHECK(ConsensusRecordStore::decode(payload) == std::pair{chain, records});
   CHECK(hex(payload) ==
         "EEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEE"  // chain id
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
         "0023359CC3B7A80501000000FF");

   // A slot: the checksum, the sequence number, the size, the payload
   std::vector<char> slot(ConsensusRecordStore::slotSize);
   ConsensusRecordStore::writeSlot(slot.data(), 0x0102030405, payload);
   CHECK(hex({slot.begin(), slot.begin() + 44}) ==
         "01C12320B5424A4CB62D11F7641FCF8E19133EFC3CE103800CB32C1427F22BA1"  // sha256 of the rest
         "0504030201000000"  // sequence number
         "22010000");  // size of the payload
   CHECK(std::vector(slot.begin() + 44, slot.begin() + 44 + payload.size()) == payload);
   CHECK(std::all_of(slot.begin() + 44 + payload.size(), slot.end(), [](char c) { return c == 0; }));

   // The header, and a whole file
   auto header = ConsensusRecordStore::header();
   CHECK(header.size() == 65536);
   CHECK(hex({header.begin(), header.begin() + 24}) ==
         "70736962636F6E73"  // "psibcons"
         "03000000"          // version
         "00000100"          // size of the header
         "00000100"          // size of a slot
         "02000000");        // number of slots
   CHECK(std::all_of(header.begin() + 24, header.end(), [](char c) { return c == 0; }));
   std::vector<char> image = header;
   image.resize(ConsensusRecordStore::fileSize);
   CHECK(ConsensusRecordStore::read(image).records.empty());
   CHECK(!ConsensusRecordStore::read(image).slot);
   std::copy(slot.begin(), slot.end(), image.begin() + 65536 + 65536);
   {
      auto state = ConsensusRecordStore::read(image);
      CHECK(state.chain == chain);
      CHECK(state.records == records);
      CHECK(state.slot == 1u);
      CHECK(state.sequence == 0x0102030405);
   }

   // A payload that is not exactly a payload is refused
   for (std::size_t n = 0; n < payload.size(); ++n)
   {
      CHECK_THROWS(ConsensusRecordStore::decode(std::span{payload.data(), n}));
   }
   payload.push_back(0);
   CHECK_THROWS(ConsensusRecordStore::decode(payload));
}

// What an update costs without a sync (the default). Not run with the
// others: test_consensus "[.record-cost]"
TEST_CASE("consensus record: the cost of an update", "[.record-cost]")
{
   TempDir dir{"psibase-consensus-record"};
   std::filesystem::create_directories(dir.path);
   ConsensusRecordStore store{dir.path / "consensus-record"};
   for (std::size_t prepares : {3u, 15u, 67u})
   {
      ConsensusRecord record{.producer = AccountNumber{"alice"}, .term = 1};
      record.prepares.assign(prepares, {AccountNumber{"bob"}, std::vector<char>(64, 'x')});
      store.store(record);
      const int count = 100000;
      auto      start = std::chrono::steady_clock::now();
      for (int i = 0; i < count; ++i)
      {
         record.bestConfirm.blockNum = i;
         store.store(record);
      }
      std::chrono::duration<double, std::micro> took = std::chrono::steady_clock::now() - start;
      WARN(prepares << " prepares (" << ConsensusRecordStore::encode({}, {record}).size()
                    << " bytes): " << took.count() / count << " microseconds for each update");
   }
}

// An update is whole or absent: a process that is killed after any number
// of bytes of it leaves the state from before the update, and the complete
// update leaves the new one.
TEST_CASE("consensus record: an update stopped at any byte leaves the previous record",
          "[record]")
{
   Checksum256 chain;
   chain.fill(0x42);
   auto make = [](TermNum term, std::size_t prepares)
   {
      ConsensusRecord record{.producer = AccountNumber{"alice"},
                             .term     = term,
                             .votedFor = AccountNumber{"bob"}};
      record.bestConfirm = {term, 100 + term, {}};
      record.bestConfirm.id.fill(static_cast<std::uint8_t>(term));
      record.bestPrepared = record.bestConfirm;
      for (std::size_t i = 0; i < prepares; ++i)
         record.prepares.push_back({AccountNumber{i + 1}, std::vector<char>(64, char(term))});
      return std::vector{record};
   };
   std::vector<char> image = ConsensusRecordStore::header();
   image.resize(ConsensusRecordStore::fileSize);
   auto slotOf = [&](std::uint32_t i)
   { return image.data() + ConsensusRecordStore::headerSize + i * ConsensusRecordStore::slotSize; };

   // The state before: two updates, so that both slots hold something
   // (the slot that the next update writes holds an older record, of
   // another size)
   auto older = make(1, 5);
   auto before = make(2, 3);
   ConsensusRecordStore::writeSlot(slotOf(0), 1, ConsensusRecordStore::encode(chain, older));
   ConsensusRecordStore::writeSlot(slotOf(1), 2, ConsensusRecordStore::encode(chain, before));
   REQUIRE(ConsensusRecordStore::read(image).records == before);

   for (std::size_t prepares : {0u, 3u, 4u, 9u})
   {
      auto after   = make(3, prepares);
      auto payload = ConsensusRecordStore::encode(chain, after);
      auto total   = ConsensusRecordStore::updateSize(payload.size());
      for (std::size_t stop = 0; stop <= total; ++stop)
      {
         auto saved = image;
         ConsensusRecordStore::writeSlot(slotOf(0), 3, payload, stop);
         auto state = ConsensusRecordStore::read(image);
         if (stop < total)
         {
            if (state.records != before || state.sequence != 2 || state.slot != 1u)
               FAIL("stopped after " << stop << " of " << total << " bytes: not the state before");
         }
         else
         {
            CHECK(state.records == after);
            CHECK(state.sequence == 3);
            CHECK(state.slot == 0u);
         }
         image = saved;
      }
   }
   // The same on a file that was written once (the other slot is empty)
   std::fill(slotOf(0), slotOf(0) + ConsensusRecordStore::slotSize, 0);
   auto payload = ConsensusRecordStore::encode(chain, make(3, 3));
   auto total   = ConsensusRecordStore::updateSize(payload.size());
   for (std::size_t stop = 0; stop < total; ++stop)
   {
      auto saved = image;
      ConsensusRecordStore::writeSlot(slotOf(0), 3, payload, stop);
      auto state = ConsensusRecordStore::read(image);
      if (state.records != before || state.sequence != 2)
         FAIL("stopped after " << stop << " of " << total << " bytes: not the state before");
      image = saved;
   }
   // and the very first update of a file: nothing, or the record
   std::fill(slotOf(1), slotOf(1) + ConsensusRecordStore::slotSize, 0);
   for (std::size_t stop = 0; stop < total; ++stop)
   {
      auto saved = image;
      ConsensusRecordStore::writeSlot(slotOf(0), 1, payload, stop);
      auto state = ConsensusRecordStore::read(image);
      if (!state.records.empty() || state.slot)
         FAIL("the first update, stopped after " << stop << " bytes: not an empty file");
      image = saved;
   }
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
      // The file has its size from the first update on
      CHECK(std::filesystem::file_size(file) == ConsensusRecordStore::fileSize);
      // Another view of the same file sees every update at once: what
      // the page cache holds is what a process that starts next reads
      ConsensusRecordStore other{file};
      alice.term = 6;
      store.store(alice);
      CHECK(ConsensusRecordStore{file}.find(alice.producer)->term == 6);
   }
   {
      ConsensusRecordStore store{file};
      REQUIRE(store.find(alice.producer));
      CHECK(*store.find(alice.producer) == alice);
      REQUIRE(store.find(bob.producer));
      CHECK(*store.find(bob.producer) == bob);
      CHECK(store.find(AccountNumber{"carol"}) == nullptr);
   }
   // The chain the file is of
   {
      ConsensusRecordStore store{file};
      CHECK(store.chainId() == Checksum256{});
      Checksum256 chain;
      chain.fill(0x5a);
      store.setChain(chain);
      CHECK(ConsensusRecordStore{file}.chainId() == chain);
      CHECK(*ConsensusRecordStore{file}.find(bob.producer) == bob);
      // A file of another chain is renamed, not removed
      Checksum256 other;
      other.fill(0x77);
      auto aside = store.setAside(other);
      CHECK(aside == dir.path / "consensus-record.chain-5A5A5A5A5A5A5A5A");
      CHECK(!std::filesystem::exists(file));
      CHECK(ConsensusRecordStore{aside}.chainId() == chain);
      CHECK(*ConsensusRecordStore{aside}.find(bob.producer) == bob);
      CHECK(store.records().empty());
      store.store(bob);
      CHECK(ConsensusRecordStore{file}.chainId() == other);
   }
   // A file that cannot be read back is not an empty record, and the
   // operator is told what can be done about it and at what risk
   auto refusal = [&]
   {
      try
      {
         ConsensusRecordStore store{file};
      }
      catch (std::exception& e)
      {
         return std::string(e.what());
      }
      return std::string();
   };
   std::string good;
   {
      // (two updates: both slots are written)
      ConsensusRecordStore store{file};
      store.store(alice);
      store.store(bob);
   }
   {
      std::ifstream in(file, std::ios::binary);
      good.assign(std::istreambuf_iterator<char>(in), {});
   }
   auto withByte = [&](std::size_t pos, char value)
   {
      auto result = good;
      result[pos] = value;
      return result;
   };
   // (both slots of the file are written: damaging both leaves no state)
   auto bothSlots = withByte(65536 + 50, 'x');
   bothSlots[65536 + 65536 + 50] = 'x';
   for (std::string content : {std::string("psibcons"), std::string("something else"),
                               // a version 2 file
                               std::string("psibcons\2\0\0\0\4\0\0\0\0\0\0\0", 20) +
                                   std::string(32, 'x'),
                               // another version, another layout
                               withByte(8, 4), withByte(16, 1),
                               // cut short
                               good.substr(0, good.size() - 1), bothSlots})
   {
      {
         std::ofstream out(file, std::ios::binary | std::ios::trunc);
         out << content;
      }
      auto message = refusal();
      INFO(message);
      CHECK(message.starts_with("The consensus record " + file.string() + " cannot be read ("));
      CHECK(message.ends_with(
          "). It holds what this node's producers have voted for and signed, and without it "
          "this node cannot know what it must not sign again, so it does not start. If you "
          "have an intact copy of the file that is at least as new as the last time this node "
          "ran as a producer, put it back. Otherwise move the file away and start the node: it "
          "then signs nothing for its first 30 seconds on this chain and keeps a new record. "
          "That is safe only if nothing this producer signed in the current term (CFT) or view "
          "(BFT) is still undecided; if you cannot tell, keep the node stopped until the chain "
          "has moved to a later term or view (an election or a view change has happened "
          "without it) and then move the file away."));
   }
   // One damaged slot is what a kill during an update leaves: the other
   // slot is the state
   {
      std::ofstream out(file, std::ios::binary | std::ios::trunc);
      out << withByte(65536 + 65536 + 50, 'x');
   }
   CHECK(refusal() == "");
   // With a sync level every update goes to the disk before store() returns
   for (auto sync : {ConsensusRecordSync::flush, ConsensusRecordSync::full})
   {
      std::filesystem::remove(file);
      ConsensusRecordStore store{file, sync};
      store.store(alice);
      store.store(bob);
      CHECK(*ConsensusRecordStore{file}.find(bob.producer) == bob);
   }
   // Records that do not fit a slot: the prepares are left out; what
   // constrains the producer is kept
   {
      std::filesystem::remove(file);
      ConsensusRecordStore store{file};
      ConsensusRecord      big = bob;
      big.bestConfirm.term     = 9;
      big.prepares.assign(300, {AccountNumber{"alice"}, std::vector<char>(300, 'x')});
      store.store(big);
      ConsensusRecordStore again{file};
      REQUIRE(again.find(bob.producer));
      CHECK(again.find(bob.producer)->bestConfirm.term == 9);
      CHECK(again.find(bob.producer)->votedFor == bob.votedFor);
      CHECK(again.find(bob.producer)->prepares.empty());
   }
   std::filesystem::remove(file);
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
   node.a()._abstain_until = mock_clock::now();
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

// A name that is not a producer of the chain has nothing to wait out: a
// node that synced or loaded a snapshot and is made a producer afterwards
// takes part at once.
TEST_CASE("a name that is not a producer gets its record at once", "[cft][record]")
{
   TEST_START(logger);
   RestartNode<CftConsensus> node({"a", "b", "c"});
   node.restart(true, true, "x");
   CHECK(node.a().producer_name() == AccountNumber{"x"});
   CHECK(!node.a()._abstain_until);
   CHECK(!!node.a()._saved_record);
   ConsensusRecordStore store{node.record};
   CHECK(store.find(AccountNumber{"x"}) != nullptr);
   // while a name that is one waits
   node.restart(true, true, "b");
   CHECK(!!node.a()._abstain_until);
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
   node.addSpare();
   node.enterView(5);
   node.send(block1);
   node.send(makePrepare(block1, "b"));
   node.send(makePrepare(block1, "c"));
   REQUIRE(node.committed(block1.id()));

   // An empty database. Without a chain the record is not used: it is
   // not known yet that it is this chain's
   node.restart(false, false);
   CHECK(!node.a()._record_applied);
   CHECK(node.a().make_view_change().best_prepared == Checksum256{});
   // The chain again, from a node that does not have the block
   node.connectSpare();
   REQUIRE(node.a().chain().get_head_state()->blockId() != Checksum256{});
   REQUIRE(node.a().chain().get_state(block1.id()) == nullptr);
   CHECK(node.a()._record_applied);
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
   // (the file is there again, for this chain, without a record of "a")
   CHECK(ConsensusRecordStore{node.record}.find(AccountNumber{"a"}) == nullptr);

   // After the wait it takes part again, in a later view
   node.a()._abstain_until = mock_clock::now();
   auto block3 = makeBlock(node.headState(), "b", 9);
   node.enterView(9);
   node.send(block3);
   CHECK(node.prepared(block3.id()));
   CHECK(ConsensusRecordStore{node.record}.find(AccountNumber{"a"}) != nullptr);
}

// The record is that of one chain. A node directory that is used for
// another chain does not take it over.
TEST_CASE("the record of another chain is set aside", "[cft][bft][record]")
{
   TEST_START(logger);
   TempDir dir{"psibase-consensus-record"};
   std::filesystem::create_directories(dir.path);
   auto        file = dir.path / "consensus-record";
   Checksum256 first;
   {
      RestartNode<BftConsensus> node({"a", "b", "c", "d"}, file);
      node.send(makeViewChange("b", 7));
      node.send(makeViewChange("c", 7));
      REQUIRE(node.a().current_term == 7);
      first = node.a().chain().chainId();
      REQUIRE(first != Checksum256{});
      CHECK(ConsensusRecordStore{file}.chainId() == first);
      CHECK(ConsensusRecordStore{file}.find(AccountNumber{"a"})->term == 7);
   }
   // The same directory (the same record file), another chain
   RestartNode<CftConsensus> node({"a", "b", "c"}, file);
   auto                      second = node.a().chain().chainId();
   REQUIRE(second != Checksum256{});
   REQUIRE(second != first);
   // Nothing of the other chain's record applies
   CHECK(node.a().current_term < 7);
   // It was renamed, not removed
   auto aside = dir.path / ("consensus-record.chain-" +
                            psio::to_hex(std::span<const char>{
                                reinterpret_cast<const char*>(first.data()), 8}));
   REQUIRE(std::filesystem::exists(aside));
   CHECK(ConsensusRecordStore{aside}.chainId() == first);
   CHECK(ConsensusRecordStore{aside}.find(AccountNumber{"a"})->term == 7);
   // On this chain the producer has no record: it signs nothing at first,
   // and then keeps a record of this chain
   CHECK(!!node.a()._abstain_until);
   node.a()._abstain_until = mock_clock::now();
   node.disconnect();
   runFor(node.ctx, 10s);
   REQUIRE(std::filesystem::exists(file));
   ConsensusRecordStore store{file};
   CHECK(store.chainId() == second);
   REQUIRE(store.find(AccountNumber{"a"}));
   CHECK(store.find(AccountNumber{"a"})->votedFor == AccountNumber{"a"});
}

// A producer that starts on an empty database has a record from before it
// had a chain; it becomes the record of the chain it gets.
TEST_CASE("a record from before the chain becomes the chain's", "[cft][record]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   TempDir                 dir{"psibase-consensus-record"};
   std::filesystem::create_directories(dir.path);
   auto               file = dir.path / "consensus-record";
   NodeSet<node_type> nodes{ctx};
   nodes.nodes.push_back(std::make_unique<TestNode<node_type>>(
       ctx, AccountNumber{"a"}, std::make_shared<CompoundProver>(), TempDatabase{}, file));
   // Written at once, for no chain
   REQUIRE(std::filesystem::exists(file));
   CHECK(ConsensusRecordStore{file}.chainId() == Checksum256{});
   CHECK(ConsensusRecordStore{file}.find(AccountNumber{"a"}) != nullptr);
   boot<CftConsensus>(nodes[0], std::vector<std::string_view>{"a"});
   runFor(ctx, 3s);
   auto chain = nodes[0].chain().chainId();
   REQUIRE(chain != Checksum256{});
   CHECK(ConsensusRecordStore{file}.chainId() == chain);
   CHECK(!nodes[0]._abstain_until);
   CHECK(nodes[0].chain().get_head_state()->blockNum() > 2);
}

// How long a producer without a record waits: a time drawn for each start,
// between five and ten minutes.
TEST_CASE("the wait of a producer without a record", "[bft][record]")
{
   TEST_START(logger);
   BftRestart node;
   auto block1 = makeBlock(node.headState(), "b", 5);
   node.enterView(5);
   node.send(block1);
   REQUIRE(node.prepared(block1.id()));

   // As the node draws it: in the range, and not the same at every start
   std::vector<mock_clock::duration> waits;
   for (int i = 0; i < 6; ++i)
   {
      std::filesystem::remove(node.record);
      node.restart();
      REQUIRE(!!node.a()._abstain_until);
      auto wait = *node.a()._abstain_until - mock_clock::now();
      CHECK(wait >= 300s);
      CHECK(wait <= 600s);
      waits.push_back(wait);
   }
   CHECK(std::ranges::any_of(waits, [&](auto w) { return w != waits[0]; }));

   // With the draw and the bounds chosen: the wait is the draw between
   // the bounds, nothing is signed before it is over, and then a record
   // is started and the producer signs
   std::filesystem::remove(node.record);
   node.restart(true, false);
   std::vector<std::pair<std::chrono::milliseconds, std::chrono::milliseconds>> asked;
   node.a()._missing_record_wait_min = 5s;
   node.a()._missing_record_wait_max = 10s;
   node.a()._draw_record_wait        = [&](auto min, auto max)
   {
      asked.push_back({min, max});
      return min + (max - min) / 4;
   };
   node.a().load_consensus_record();
   REQUIRE(asked == std::vector{std::pair{std::chrono::milliseconds{5000},
                                          std::chrono::milliseconds{10000}}});
   REQUIRE(!!node.a()._abstain_until);
   CHECK(*node.a()._abstain_until - mock_clock::now() == 6250ms);
   node.connect();
   auto block2 = makeBlock(node.headState(), "b", 9);
   auto block3 = makeBlock(block2, "b", 9);
   node.enterView(9);
   node.send(block2);
   CHECK(node.head().blockId == block2.id());
   CHECK(!node.prepared(block2.id()));
   CHECK(ConsensusRecordStore{node.record}.find(AccountNumber{"a"}) == nullptr);
   // (the mock clock moves from timer to timer)
   timer_type timer(node.ctx);
   auto       wait = [&](mock_clock::duration d)
   {
      timer.expires_after(d);
      timer.async_wait([](const std::error_code&) {});
      runFor(node.ctx, d);
   };
   wait(6s);
   REQUIRE(mock_clock::now() < *node.a()._abstain_until);
   node.send(makePrepare(block2, "b"));
   CHECK(!node.prepared(block2.id()));
   wait(1s);
   REQUIRE(mock_clock::now() >= *node.a()._abstain_until);
   node.send(block3);
   CHECK(node.prepared(block3.id()));
   CHECK(!node.a()._abstain_until);
   CHECK(ConsensusRecordStore{node.record}.find(AccountNumber{"a"}) != nullptr);
}

// The operator's word that the producer has signed nothing that is still
// undecided ends the wait.
TEST_CASE("the wait of a producer without a record can be skipped", "[bft][record]")
{
   TEST_START(logger);
   BftRestart node;
   auto block1 = makeBlock(node.headState(), "b", 5);
   node.enterView(5);
   node.send(block1);
   REQUIRE(node.prepared(block1.id()));

   std::filesystem::remove(node.record);
   node.restart();
   REQUIRE(!!node.a()._abstain_until);
   // (as psinode --skip-consensus-record-wait sets it before the record
   // is looked for)
   node.a()._skip_record_wait = true;
   node.a().load_consensus_record();
   CHECK(!node.a()._abstain_until);
   CHECK(!!node.a()._saved_record);
   auto block2 = makeBlock(node.headState(), "b", 9);
   node.enterView(9);
   node.send(block2);
   CHECK(node.prepared(block2.id()));

   // With a record there is nothing to skip: the record holds
   node.restart(true, false);
   node.a()._skip_record_wait = true;
   node.a().load_consensus_record();
   CHECK(!node.a()._abstain_until);
   CHECK(node.a().current_term == 9);
   CHECK(orderToXid(node.a().best_confirm).id() == block2.id());
   node.connect();
   auto block3 = makeSibling(block2);
   node.enterView(9);
   node.send(block3);
   CHECK(!node.prepared(block3.id()));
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
