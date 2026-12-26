// What a producer keeps across a restart (ConsensusRecord.hpp), and that it
// honours it: a producer votes, prepares, commits or announces a view, is
// destroyed and created again from its database and its record file, and is
// then offered the choice that conflicts with what it signed.

#include <psibase/ConsensusRecord.hpp>
#include <psibase/bft.hpp>
#include <psibase/cft.hpp>
#include <psibase/finally.hpp>

#include <psibase/log.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>

#include <boost/asio/io_context.hpp>

#include <filesystem>
#include <fstream>

#include <fcntl.h>
#include <signal.h>
#include <sys/stat.h>
#include <unistd.h>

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
      // prover: what "a" signs with until it is restarted (a test that
      // takes its key away)
      explicit RestartNode(const std::vector<std::string_view>& producers,
                           std::filesystem::path                recordFile = {},
                           std::shared_ptr<psibase::Prover>     prover =
                               std::make_shared<CompoundProver>())
      {
         std::filesystem::create_directories(dir.path);
         record = recordFile.empty() ? dir.path / "consensus-record" : recordFile;
         // "a" boots the chain itself: the one start without a record
         // that does not wait
         nodes.nodes.push_back(std::make_unique<TestNode<node_type>>(
             ctx, scriptProducer("a"), std::move(prover), TempDatabase{}, record));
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
         nodes[0].async_shutdown(false);
         nodes[0].consensus().cancel();
         nodes[0]._record_timer.cancel();
         ctx.poll();
         ctx.restart();
         TempDatabase db = sameDatabase ? nodes.nodes[0]->db : TempDatabase{};
         nodes.nodes[0].reset();
         nodes.nodes[0] = std::make_unique<TestNode<node_type>>(
             ctx, scriptProducer(name), std::make_shared<CompoundProver>(), std::move(db), record,
             [this](node_type& node)
             {
                node._recall_answer_time = answerTime;
                node._recall_sync_time   = syncTime;
                if (configure)
                   configure(node);
             });
         if (reconnect)
            connect();
      }
      // The wait of a producer without a record, chosen: the next start
      // waits exactly this long
      void waitFor(std::chrono::milliseconds wait)
      {
         configure = [wait](node_type& node)
         {
            node._missing_record_wait_min = wait;
            node._missing_record_wait_max = wait;
            node._draw_record_wait        = [](auto min, auto) { return min; };
         };
      }
      // Time passes (the mock clock moves from timer to timer)
      void pass(mock_clock::duration d)
      {
         timer_type timer(ctx);
         timer.expires_after(d);
         timer.async_wait([](const std::error_code&) {});
         runFor(ctx, d);
      }
      bool waiting() { return !!a()._abstain_until; }
      // Ends the wait of the node now
      void endWait()
      {
         a()._abstain_until = a()._record_now();
         pass(1s);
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
         nodes[via].sendto(nodes[0].producer_name(), message);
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
      // The node that the test's messages are sent through: "main", or
      // the spare once the node is connected to that one only
      std::size_t via = 1;
      // What a restarted node is given before it is named (TestNode)
      std::function<void(node_type&)> configure;
      // How long the first signature of a producer without a record waits
      // for what its peers hold (blocknet.hpp _recall_answer_time; ten
      // seconds in a node). None unless the test is about it: the tests
      // of the wait count its seconds.
      std::chrono::milliseconds answerTime{0};
      // and how much longer it waits for a block that its own view change
      // named (_recall_sync_time; five minutes in a node)
      std::chrono::milliseconds syncTime{0};
      NodeSet<node_type>      nodes{ctx};
   };

   // A look at a record file that takes no lock: the node of the test
   // holds it
   ConsensusRecordStore peek(const std::filesystem::path& file)
   {
      return ConsensusRecordStore{file, ConsensusRecordSync::none, false};
   }

   std::string hex(const std::vector<char>& data)
   {
      return psio::to_hex(std::span<const char>{data.data(), data.size()});
   }
}  // namespace

// The bytes of the file. rust/node/psinode/src/consensus_record.rs has the same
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
         "00000000008F1709"  // alice: term 7, voted for bob, nothing else
         "07000000"
         "0000000000C05D5C"
         "00000000000000000000000000000000000000000000000000000000000000000000000000000000"  // bestConfirm
         "00000000000000000000000000000000000000000000000000000000000000000000000000000000"  // bestPrepared
         "00000000"  // no prepares
         "00"  // no nextPrepares
         "0000000000C05D5C"  // bob: term 0x01020304, no vote
         "04030201"
         "0000000000000000"
         "0900000014131211ABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABAB"  // bestConfirm
         "0800000024232221CDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCDCD"  // bestPrepared
         "02000000"  // two prepares
         "00000000008F170903000000010203"
         "0000000000C05D5C00000000"
         "01"  // nextPrepares
         "01000000"
         "0000000000ECF84A01000000FF");

   // A slot: the checksum, the sequence number, the size, the payload
   std::vector<char> slot(ConsensusRecordStore::slotSize);
   ConsensusRecordStore::writeSlot(slot.data(), 0x0102030405, payload);
   CHECK(hex({slot.begin(), slot.begin() + 44}) ==
         "64B637F476B71CCC4DF0AF8CA68471C6DB9C17FC27379A346908469030B0C8C2"  // sha256 of the rest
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
      // The file has all its blocks when it is made, before anything is
      // written into a slot: none of it is a hole that a full disk could
      // fail to fill later, under a mapped page. (Where a file that is
      // only sized keeps its holes, as on Linux, this is what tells the
      // two apart. APFS reports all the blocks for such a file once it
      // has been closed, so there this passes either way.)
      store.reserve();
      {
         struct stat st;
         REQUIRE(::stat(file.c_str(), &st) == 0);
         CHECK(static_cast<std::size_t>(st.st_size) == ConsensusRecordStore::fileSize);
         CHECK(static_cast<std::size_t>(st.st_blocks) * 512 >= ConsensusRecordStore::fileSize);
      }
      CHECK(store.writes() == 0);
      CHECK(peek(file).records().empty());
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
      auto other = peek(file);
      alice.term = 6;
      store.store(alice);
      CHECK(peek(file).find(alice.producer)->term == 6);
      // One process has the file. A second store on it does not open,
      // and says why (psinode then does not start)
      try
      {
         ConsensusRecordStore second{file};
         FAIL("a second store opened the file");
      }
      catch (std::exception& e)
      {
         CHECK(std::string(e.what()) == ConsensusRecordStore::inUse(file));
         CHECK(std::string(e.what()).find("is in use by another process") != std::string::npos);
      }
   }
   // (the lock goes with the store, as with the process)
   CHECK_NOTHROW(ConsensusRecordStore{file});
   // A file that cannot be made is an error of the update, and no file
   // is left half made: here the directory takes no file
   {
      auto sub = dir.path / "readonly";
      std::filesystem::create_directories(sub);
      ConsensusRecordStore store{sub / "consensus-record"};
      std::filesystem::permissions(sub, std::filesystem::perms::owner_read |
                                            std::filesystem::perms::owner_exec);
      CHECK_THROWS(store.store(alice));
      CHECK(store.find(alice.producer) == nullptr);
      std::filesystem::permissions(sub, std::filesystem::perms::owner_all);
      CHECK(!std::filesystem::exists(sub / "consensus-record"));
      CHECK_NOTHROW(store.store(alice));
      CHECK(peek(sub / "consensus-record").find(alice.producer) != nullptr);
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
      // Records from before any chain (a file of an earlier build) are
      // not those of the chain the node then gets
      CHECK(store.forChain(chain) == 2);
      CHECK(store.records().empty());
      CHECK(store.chainId() == chain);
      store.store(bob);
      CHECK(peek(file).chainId() == chain);
      CHECK(*peek(file).find(bob.producer) == bob);
      CHECK(peek(file).find(alice.producer) == nullptr);
      // A file of another chain is renamed, not removed
      Checksum256 other;
      other.fill(0x77);
      auto aside = store.setAside(other);
      CHECK(aside == dir.path / "consensus-record.chain-5A5A5A5A5A5A5A5A");
      CHECK(!std::filesystem::exists(file));
      CHECK(peek(aside).chainId() == chain);
      CHECK(*peek(aside).find(bob.producer) == bob);
      CHECK(store.records().empty());
      store.store(bob);
      CHECK(peek(file).chainId() == other);
      // and never over a file that was set aside before: the directory
      // goes back and forth between two chains
      auto aside2 = store.setAside(chain);
      CHECK(aside2 == dir.path / "consensus-record.chain-7777777777777777");
      store.store(alice);
      auto aside3 = store.setAside(other);
      CHECK(aside3 == dir.path / "consensus-record.chain-5A5A5A5A5A5A5A5A.1");
      store.store(alice);
      auto aside4 = store.setAside(chain);
      CHECK(aside4 == dir.path / "consensus-record.chain-7777777777777777.1");
      store.store(alice);
      auto aside5 = store.setAside(other);
      CHECK(aside5 == dir.path / "consensus-record.chain-5A5A5A5A5A5A5A5A.2");
      // each is what it was when it was set aside
      CHECK(*peek(aside).find(bob.producer) == bob);
      CHECK(peek(aside).find(alice.producer) == nullptr);
      CHECK(*peek(aside2).find(bob.producer) == bob);
      CHECK(*peek(aside3).find(alice.producer) == alice);
      CHECK(peek(aside3).find(bob.producer) == nullptr);
      CHECK(peek(aside3).chainId() == chain);
      CHECK(peek(aside4).chainId() == other);
      store.store(bob);
      CHECK(peek(file).chainId() == other);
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
          "ran as a producer, put it back. Otherwise move the file away and start the node: its "
          "producer then signs nothing for a time between 5 and 10 minutes (unless "
          "consensus-record-wait-min and consensus-record-wait-max say otherwise), drawn at random, "
          "counted from the start, and then keeps a new record. The wait is there so that "
          "whatever this producer signed before has been decided or has timed out. Only if you "
          "know that nothing it signed in the current term (CFT) or view (BFT) is still "
          "undecided, you can end the wait by starting the node with "
          "--skip-consensus-record-wait."));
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
      CHECK(*peek(file).find(bob.producer) == bob);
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
      auto again = peek(file);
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
   CHECK(node.waiting());
   node.send(RequestVoteRequest{6, AccountNumber{"a"}, head.header.blockNum, head.header.term,
                                Claim{}});
   CHECK(!node.a()._saved_record);
   {
      auto store = peek(node.record);
      CHECK(store.find(AccountNumber{"c"}) == nullptr);
   }
   // Later it does, and what it then votes as "c" is the record of "c"
   node.endWait();
   CHECK(!node.waiting());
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

   auto store = peek(node.record);
   CHECK(store.records().size() == 2);
}

// The wait does not ask whether the name is a producer at this node's
// head. (An earlier rule gave a name that was not one its record at once.)
TEST_CASE("a name that is not a producer at the head waits like any other", "[cft][record]")
{
   TEST_START(logger);
   RestartNode<CftConsensus> node({"a", "b", "c"});
   node.waitFor(20s);
   node.restart(true, true, "x");
   CHECK(node.a().producer_name() == AccountNumber{"x"});
   CHECK(node.waiting());
   CHECK(!node.a()._saved_record);
   CHECK(peek(node.record).find(AccountNumber{"x"}) == nullptr);
   // When the wait is over this process has waited: if the chain makes
   // the name a producer now, it starts its record and signs. Nothing is
   // stored before that: a record that is found says that the producer
   // has signed under it, and this name has not (blocknet.hpp
   // _recall_open).
   node.pass(19s);
   CHECK(node.waiting());
   node.pass(2s);
   CHECK(!node.waiting());
   CHECK(node.a()._recall_open);
   CHECK(!node.a()._saved_record);
   CHECK(peek(node.record).find(AccountNumber{"x"}) == nullptr);
   // So a node that is restarted before the name is a producer waits
   // again (a name that never is one waits at every start, and signs
   // nothing either way)
   node.restart(true, true, "x");
   CHECK(node.waiting());
   CHECK(node.a()._recall_open);
   CHECK(!node.a()._saved_record);
}

// The case that rule got wrong. A database from an old backup (or a sync
// from genesis) has a head at which the name is not a producer; the chain
// has since made it one, and it may have signed as one. The node syncs
// forward into being a producer, and must not sign before the wait is over.
TEST_CASE("a producer that starts from a stale database waits", "[cft][record]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   TempDir                 dir{"psibase-consensus-record"};
   std::filesystem::create_directories(dir.path);
   auto               file = dir.path / "consensus-record";
   NodeSet<node_type> nodes{ctx};
   AccountNumber      x{"x"};
   // (a, b, c keep no record: they are not what is tested)
   setup<CftConsensus>(nodes, std::vector<std::string_view>{"a", "b", "c"});
   nodes.add(x);
   nodes.connect_all();
   runFor(ctx, 5s);
   auto stale = std::move(nodes.nodes[3]);
   nodes.nodes.pop_back();
   REQUIRE(stale->node.chain().get_head_state()->blockNum() > 1);
   REQUIRE(!stale->node.is_producer());
   // The backup is taken here: x stops
   for (int i = 0; i < 3; ++i)
      NodeSet<node_type>::adjust_connection(nodes[i], stale->node, false, {});
   ctx.poll();
   ctx.restart();
   stale->node.async_shutdown(false);
   stale->node.consensus().cancel();
   ctx.poll();
   ctx.restart();
   TempDatabase db = stale->db;
   stale.reset();
   // The chain makes x a producer. (The election timers are random: at
   // this moment there can be no leader, and then no block is open. Seen
   // once in some dozens of runs, as a null pointer here.)
   for (int i = 0; i < 60 && !nodes.getBlockContext(); ++i)
      runFor(ctx, 1s);
   REQUIRE(nodes.getBlockContext() != nullptr);
   setProducers(nodes.getBlockContext(), cft("a", "b", "c", "x"));
   runFor(ctx, 15s);
   auto leader = [&]() -> node_type&
   {
      for (int i = 0; i < 3; ++i)
         if (nodes[i]._state == node_type::producer_state::leader)
            return nodes[i];
      FAIL("no leader");
      return nodes[0];
   };
   REQUIRE(leader().is_producer(x));
   REQUIRE(leader().chain().get_head_state()->producers->isProducer(x));
   auto confirmedByX = [&]
   {
      auto idx = leader().active_producers[0]->getIndex(x);
      REQUIRE(!!idx);
      return leader().match_index[0][*idx];
   };
   CHECK(confirmedByX() == 0);

   // x starts again from the backup, with no record
   stale = std::make_unique<TestNode<node_type>>(
       ctx, x, std::make_shared<CompoundProver>(), std::move(db), file,
       [](node_type& node)
       {
          node._missing_record_wait_min = 20s;
          node._missing_record_wait_max = 20s;
          node._draw_record_wait        = [](auto min, auto) { return min; };
       });
   nodes.nodes.push_back(std::move(stale));
   auto& node = nodes[3];
   // At its head x is not a producer
   REQUIRE(!node.is_producer());
   CHECK(!!node._abstain_until);
   CHECK(!node._saved_record);
   nodes.connect_all();
   runFor(ctx, 10s);
   // It has caught up and is a producer; it has signed nothing
   REQUIRE(node.is_producer());
   REQUIRE(node.chain().get_head_state()->blockNum() + 2 >=
           leader().chain().get_head_state()->blockNum());
   CHECK(!!node._abstain_until);
   CHECK(!node._saved_record);
   CHECK(confirmedByX() == 0);
   CHECK(peek(file).find(x) == nullptr);
   // After the wait it confirms blocks like the others
   runFor(ctx, 15s);
   CHECK(!node._abstain_until);
   CHECK(!!node._saved_record);
   CHECK(confirmedByX() > 0);
   CHECK(peek(file).find(x) != nullptr);
   node._record_timer.cancel();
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

// A producer that may not sign is no candidate: it does not move to a new
// term, does not vote for itself, and an answer to a request it made before
// it was restarted does not make it leader.
TEST_CASE("cft: a producer that waits for its record is not elected", "[cft][record]")
{
   TEST_START(logger);
   RestartNode<CftConsensus> node({"a", "b", "c"});
   auto                      head = node.head();
   std::filesystem::remove(node.record);
   node.waitFor(60s);
   node.restart();
   REQUIRE(node.waiting());
   auto term = node.a().current_term;
   // Nobody leads: its election timer expires, more than once
   node.pass(20s);
   CHECK(node.a().current_term == term);
   CHECK(node.a().voted_for == AccountNumber{});
   CHECK(node.a()._state == node_type::producer_state::follower);
   CHECK(node.a().votes_for_me[0].empty());
   // The answers to what it asked in its earlier life: for the term it
   // is in, and for the next
   for (TermNum t : {node.a().current_term, node.a().current_term + 1})
   {
      for (auto voter : {"b", "c"})
         node.send(RequestVoteResponse{.term         = t,
                                       .candidate_id = AccountNumber{"a"},
                                       .voter_id     = AccountNumber{voter},
                                       .vote_granted = true,
                                       .signer       = Claim{}});
   }
   node.pass(3s);
   CHECK(node.a()._state != node_type::producer_state::leader);
   CHECK(node.a().chain().getBlockContext() == nullptr);
   CHECK(node.head().blockId == head.blockId);
   CHECK(!node.a()._saved_record);

   // After the wait it stands for election when its timer expires, as any
   // follower does, and with the votes it leads
   node.pass(60s);
   REQUIRE(!node.waiting());
   REQUIRE(node.a()._state == node_type::producer_state::candidate);
   CHECK(node.a().voted_for == AccountNumber{"a"});
   node.send(RequestVoteResponse{.term         = node.a().current_term,
                                 .candidate_id = AccountNumber{"a"},
                                 .voter_id     = AccountNumber{"b"},
                                 .vote_granted = true,
                                 .signer       = Claim{}});
   CHECK(node.a()._state == node_type::producer_state::leader);
   CHECK(node.a().chain().getBlockContext() != nullptr);
}

// The same when the record cannot be written.
TEST_CASE("cft: a producer that cannot write its record is not elected", "[cft][record]")
{
   TEST_START(logger);
   TempDir dir{"psibase-consensus-record"};
   RestartNode<CftConsensus> node({"a", "b", "c"}, dir.path / "missing" / "consensus-record");
   auto                      head = node.head();
   auto                      term = node.a().current_term;
   node.pass(20s);
   CHECK(node.a().current_term == term);
   CHECK(node.a()._state == node_type::producer_state::follower);
   for (TermNum t : {node.a().current_term, node.a().current_term + 1})
   {
      for (auto voter : {"b", "c"})
         node.send(RequestVoteResponse{.term         = t,
                                       .candidate_id = AccountNumber{"a"},
                                       .voter_id     = AccountNumber{voter},
                                       .vote_granted = true,
                                       .signer       = Claim{}});
   }
   node.pass(3s);
   CHECK(node.a()._state != node_type::producer_state::leader);
   CHECK(node.a().chain().getBlockContext() == nullptr);
   CHECK(node.head().blockId == head.blockId);
}

// ---------------------------------------------------------------------
// BFT
// ---------------------------------------------------------------------

namespace
{
   // These views specify the leader by position in the sorted producer set.
   // Map the roles before RestartNode boots and until it has shut down.
   struct BftRestart : private ScriptedProducers, RestartNode<BftConsensus>
   {
      explicit BftRestart(
          std::filesystem::path            recordFile = {},
          std::shared_ptr<psibase::Prover> prover     = std::make_shared<CompoundProver>())
          : RestartNode<BftConsensus>({"a", "b", "c", "d"},
                                      std::move(recordFile),
                                      std::move(prover))
      {
      }
      // The view changes of two other producers bring the node to their
      // view; with its own that is a quorum, and the view is ready.
      void enterView(TermNum view)
      {
         send(makeViewChange("b", view));
         send(makeViewChange("c", view));
      }
      // The view is ready without the node's own view change: the three
      // others are a quorum. A node that announces nothing (it waits for
      // its record, or cannot write it) is then held by nothing but the
      // check of the record itself.
      void othersEnterView(TermNum view)
      {
         enterView(view);
         send(makeViewChange("d", view));
         REQUIRE(a().current_term == view);
         REQUIRE(a().is_term_ready());
      }
      // The node's own view change as its peers hold it from before it was
      // restarted, which they send it when it connects
      void ownViewChange(TermNum view) { send(makeViewChange("a", view)); }
   };
}  // namespace

TEST_CASE("bft: a prepared block is kept across a restart", "[bft][record]")
{
   TEST_START(logger);
   BftRestart node;

   auto two    = makeSiblings(makeBlock(node.headState(), "b", 5));
   auto block1 = two.lesser;
   auto block2 = two.greater;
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

   auto two    = makeSiblings(makeBlock(node.headState(), "b", 5));
   auto block1 = two.lesser;
   auto block2 = two.greater;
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
      auto store = peek(node.record);
      REQUIRE(store.find(scriptProducer("a")));
      CHECK(store.find(scriptProducer("a"))->term == 7);
   }
   node.connect();
   // A block of a view that it left, with view changes for that view
   node.enterView(5);
   node.send(block1);
   CHECK(node.a().current_term == 7);
   CHECK(!node.prepared(block1.id()));
}

// gofractally/psibase#2679. A producer's own certificate for a block of
// the joint phase, after a restart. a of [a,c,d,e] (next set [a,b,c,d])
// sees the joint block prepared by c, d and itself, a quorum of both sets,
// records that and signs its commit. It is restarted, and a peer that
// holds the prepares of c, d and e sends it those: in memory a now has
// three of the first set and two of the next. Then a announces a new
// view.
//
// Fails if a's view change does not name the block (a producer that has
// signed a commit for a block and names nothing lets a view start below
// it), if it does not carry the recorded prepares (the ones in memory do
// not prove the block to the next set), or if the record no longer holds
// the quorum afterwards (it must never be replaced by less).
TEST_CASE("bft: a restarted producer keeps its proof of a joint block", "[bft][record]")
{
   TEST_START(logger);
   // (the letters are roles by account number, as in the other scripted cases)
   ScriptedProducers         roles;
   RestartNode<BftConsensus> node({"a", "c", "d", "e"});
   auto                      enter = [&](TermNum view)
   {
      for (auto producer : {"e", "c", "d"})
         node.send(makeViewChange(producer, view));
   };
   auto names = [](const auto& confirms)
   {
      std::vector<AccountNumber> result;
      for (const auto& confirm : confirms)
         result.push_back(confirm.producer);
      return result;
   };
   const std::vector<AccountNumber> quorum = makeAccounts({"a", "c", "d"});

   enter(3);
   auto block1 = makeBlock(node.headState(), "e", 3);
   auto start  = makeBlock(block1, "e", 3, setProducers(bft("a", "b", "c", "d")));
   auto joint  = makeBlock(start, "e", 3);
   node.send(block1);
   node.send(start);
   enter(3);
   node.send(joint);
   enter(3);
   node.send(makePrepare(joint, "c"));
   node.send(makePrepare(joint, "d"));
   REQUIRE(node.head().blockId == joint.id());
   {
      auto* state = node.a().chain().get_state(joint.id());
      REQUIRE(state != nullptr);
      REQUIRE(!!state->nextProducers);
   }
   REQUIRE(node.committed(joint.id()));
   // a does not know the block irreversible
   REQUIRE(node.a().chain().commit_index() < joint.info().header.blockNum);
   {
      auto store = peek(node.record);
      REQUIRE(store.find(scriptProducer("a")));
      REQUIRE(names(store.find(scriptProducer("a"))->prepares) == quorum);
   }

   node.restart();
   node.send(makePrepare(joint, "c"));
   node.send(makePrepare(joint, "d"));
   node.send(makePrepare(joint, "e"));
   // What the case rests on: in memory a holds the prepares of c, d and
   // e and no other, its own neither
   {
      auto pos = node.a().confirmations.find(joint.id());
      REQUIRE(pos != node.a().confirmations.end());
      std::vector<AccountNumber> held;
      for (const auto& msg : pos->second.prepares)
         held.push_back(msg.data->producer().unpack());
      std::ranges::sort(held);
      REQUIRE(held == makeAccounts({"c", "d", "e"}));
   }

   // One producer goes on to view 5, and a announces the next view. That
   // is the first view change a signs after the restart, and it is read
   // as its peer holds it. (Not what make_view_change() says later: a
   // leads view 4, a peer sends a producer its own view change back, and
   // a leader takes the prepares of a view change that proves its block,
   // its own among them.)
   node.send(makeViewChange("e", 5));
   REQUIRE(node.a().current_term > 3);
   auto& main = node.nodes[1];
   auto  idx  = main.active_producers[0]->getIndex(scriptProducer("a"));
   REQUIRE(idx);
   REQUIRE(main.producer_views[0][*idx].best_message);
   ViewChangeMessage sent = main.producer_views[0][*idx].best_message->data->unpack();
   REQUIRE(sent.term == node.a().current_term);
   CHECK(sent.best_prepared == joint.id());
   CHECK(sent.best_prepared_term == 3);
   CHECK(names(sent.prepares) == quorum);
   REQUIRE(!!sent.nextPrepares);
   CHECK(names(*sent.nextPrepares) == quorum);
   {
      auto* state = node.a().chain().get_state(joint.id());
      REQUIRE(state != nullptr);
      CHECK_NOTHROW(node.a().template verifyMsig<PrepareMessage>(
          state->getProdsAuthRevision(), state->blockId(), sent.prepares, *state->producers));
      CHECK_NOTHROW(node.a().template verifyMsig<PrepareMessage>(
          state->nextProducers->authState->revision, state->blockId(), *sent.nextPrepares,
          *state->nextProducers));
   }
   // The record as it is on disk
   {
      auto  store  = peek(node.record);
      auto* record = store.find(scriptProducer("a"));
      REQUIRE(record);
      CHECK(record->bestPrepared.id == joint.id());
      // (the recorded three, and e's once a has taken its own view
      // change back: never less than the proof it had)
      CHECK(std::ranges::includes(names(record->prepares), quorum));
      REQUIRE(!!record->nextPrepares);
      CHECK(names(*record->nextPrepares) == quorum);
   }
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
   REQUIRE(produced.header.producer == scriptProducer("a"));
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

   auto two    = makeSiblings(makeBlock(node.headState(), "b", 5));
   auto block1 = two.lesser;
   auto block2 = two.greater;
   node.enterView(5);
   node.send(block1);
   REQUIRE(node.prepared(block1.id()));

   std::filesystem::remove(node.record);
   node.waitFor(60s);
   node.restart();
   REQUIRE(node.waiting());
   CHECK(orderToXid(node.a().best_confirm).id() == Checksum256{});
   // The block that conflicts with the one it prepared, which it no
   // longer knows about. The view is ready and the block can be prepared:
   // only the missing record keeps the node from it.
   node.othersEnterView(5);
   node.send(block2);
   CHECK(node.head().blockId == block2.id());
   REQUIRE(node.a().can_prepare(node.a().chain().get_state(block2.id())));
   CHECK(!node.prepared(block2.id()));
   // nor does it commit it when the others have prepared it
   node.send(makePrepare(block2, "b"));
   node.send(makePrepare(block2, "c"));
   node.send(makePrepare(block2, "d"));
   CHECK(!node.committed(block2.id()));
   // or announce its view (nothing is recorded, so nothing was signed)
   CHECK(!node.a()._saved_record);
   CHECK(!std::filesystem::exists(node.record));

   // After the wait it takes part again: it announces its view, and
   // signs in a later one
   node.pass(61s);
   CHECK(!node.waiting());
   CHECK(!node.a().is_view_outdated());
   auto block3 = makeBlock(node.headState(), "b", 9);
   node.othersEnterView(9);
   node.send(block3);
   CHECK(node.prepared(block3.id()));
   CHECK(peek(node.record).find(scriptProducer("a")) != nullptr);
}

// Leading is signing. The peers of a restarted producer send it the view
// changes they hold, its own from before the restart among them: it finds
// the view ready and itself its leader. It must not produce.
TEST_CASE("bft: a producer that waits for its record does not lead", "[bft][record]")
{
   TEST_START(logger);
   BftRestart node;
   // "a" is the leader of view 4
   node.enterView(4);
   REQUIRE(node.a().chain().getBlockContext() != nullptr);
   auto head = node.head();

   std::filesystem::remove(node.record);
   // (shorter than the timeout of a view, 10 s: the view is still 4 when
   // the wait is over)
   node.waitFor(8s);
   node.restart();
   REQUIRE(node.waiting());
   for (auto producer : {"b", "c", "d"})
      node.send(makeViewChange(producer, 4));
   REQUIRE(node.a().current_term == 4);
   node.ownViewChange(4);
   REQUIRE(node.a().is_leader());
   REQUIRE(node.a().is_term_ready());
   CHECK(node.a()._state == node_type::producer_state::follower);
   CHECK(node.a().chain().getBlockContext() == nullptr);
   node.pass(5s);
   CHECK(node.a().chain().getBlockContext() == nullptr);
   CHECK(node.head().blockId == head.blockId);
   CHECK(!node.a()._saved_record);

   // When the wait is over it announces its view, and that makes it lead
   node.pass(4s);
   REQUIRE(!node.waiting());
   REQUIRE(node.a().current_term == 4);
   CHECK(!!node.a()._saved_record);
   CHECK(node.a()._state == node_type::producer_state::leader);
   CHECK(node.a().chain().getBlockContext() != nullptr);
}

// A leader that may no longer sign (the node was given another name while
// it led, and that name has no record) produces no further block.
TEST_CASE("bft: a leader that may not sign stops producing", "[bft][record]")
{
   TEST_START(logger);
   BftRestart node;
   node.enterView(4);
   REQUIRE(node.a()._state == node_type::producer_state::leader);
   // (as if the wait had begun)
   node.a()._abstain_until = node.a()._record_now() + std::chrono::seconds(60);
   node.a().wait_for_record();
   auto head = node.head();
   node.pass(5s);
   CHECK(node.a()._state == node_type::producer_state::follower);
   CHECK(node.a().chain().getBlockContext() == nullptr);
   CHECK(node.head().blockId == head.blockId);
}

// The same when the record cannot be written: no view change, no block.
TEST_CASE("bft: a producer that cannot write its record does not lead", "[bft][record]")
{
   TEST_START(logger);
   TempDir    dir{"psibase-consensus-record"};
   BftRestart node(dir.path / "missing" / "consensus-record");
   auto       head = node.head();
   for (auto producer : {"b", "c", "d", "a"})
      node.send(makeViewChange(producer, 4));
   REQUIRE(node.a().current_term == 4);
   REQUIRE(node.a().is_leader());
   REQUIRE(node.a().is_term_ready());
   CHECK(node.a()._state == node_type::producer_state::follower);
   CHECK(node.a().chain().getBlockContext() == nullptr);
   node.pass(5s);
   CHECK(node.a().chain().getBlockContext() == nullptr);
   CHECK(node.head().blockId == head.blockId);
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
      CHECK(peek(file).chainId() == first);
      CHECK(peek(file).find(AccountNumber{"a"})->term == 7);
      node.a()._record_timer.cancel();
   }
   auto aside = dir.path / ("consensus-record.chain-" +
                            psio::to_hex(std::span<const char>{
                                reinterpret_cast<const char*>(first.data()), 8}));
   // The same directory (the same record file), another chain. The node
   // boots that chain itself: its record there starts at once
   {
      RestartNode<CftConsensus> node({"a", "b", "c"}, file);
      auto                      second = node.a().chain().chainId();
      REQUIRE(second != Checksum256{});
      REQUIRE(second != first);
      // Nothing of the other chain's record applies
      CHECK(node.a().current_term < 7);
      // It was renamed, not removed
      REQUIRE(std::filesystem::exists(aside));
      CHECK(peek(aside).chainId() == first);
      CHECK(peek(aside).find(AccountNumber{"a"})->term == 7);
      CHECK(!node.waiting());
      CHECK(peek(file).chainId() == second);
      CHECK(peek(file).find(AccountNumber{"a"}) != nullptr);

      // A chain that the node did not boot, in a directory with the
      // record of another: set aside as well, and the producer waits
      std::filesystem::remove(file);
      std::filesystem::copy_file(aside, file);
      node.waitFor(30s);
      node.restart();
      CHECK(node.a().current_term < 7);
      CHECK(std::filesystem::exists(aside.string() + ".1"));
      CHECK(peek(aside.string() + ".1").find(AccountNumber{"a"})->term == 7);
      CHECK(node.waiting());
      node.disconnect();
      node.pass(45s);
      REQUIRE(std::filesystem::exists(file));
      auto store = peek(file);
      CHECK(store.chainId() == second);
      REQUIRE(store.find(AccountNumber{"a"}));
      CHECK(store.find(AccountNumber{"a"})->votedFor == AccountNumber{"a"});
   }
}

// The one start without a record that does not wait: the process that
// boots the chain. Nothing was signed on that chain before its first block.
TEST_CASE("the node that boots a chain has its record at once", "[cft][record]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   TempDir                 dir{"psibase-consensus-record"};
   std::filesystem::create_directories(dir.path);
   auto               file = dir.path / "consensus-record";
   NodeSet<node_type> nodes{ctx};
   nodes.nodes.push_back(std::make_unique<TestNode<node_type>>(
       ctx, AccountNumber{"a"}, std::make_shared<CompoundProver>(), TempDatabase{}, file));
   // Before there is a chain there is nothing to record, and nothing is
   // written (a record is of a chain)
   CHECK(!std::filesystem::exists(file));
   CHECK(!nodes[0]._saved_record);
   CHECK(!nodes[0]._record_applied);
   boot<CftConsensus>(nodes[0], std::vector<std::string_view>{"a"});
   auto chain = nodes[0].chain().chainId();
   REQUIRE(chain != Checksum256{});
   CHECK(!nodes[0]._abstain_until);
   CHECK(!!nodes[0]._saved_record);
   CHECK(peek(file).chainId() == chain);
   CHECK(peek(file).find(AccountNumber{"a"}) != nullptr);
   runFor(ctx, 3s);
   CHECK(nodes[0].chain().get_head_state()->blockNum() > 2);
   nodes[0]._record_timer.cancel();
}

// A chain that is learned from peers is not a chain the node booted, also
// when the node started with an empty directory: that is what a lost disk
// looks like, or a new machine under the name of an old producer.
TEST_CASE("a producer that learns its chain from peers waits", "[cft][bft][record]")
{
   TEST_START(logger);
   BftRestart node;
   auto two    = makeSiblings(makeBlock(node.headState(), "b", 5));
   auto block1 = two.lesser;
   auto block2 = two.greater;
   node.enterView(5);
   node.send(block1);
   REQUIRE(node.prepared(block1.id()));
   node.addSpare();

   // Everything is lost: the database and the record
   std::filesystem::remove(node.record);
   node.waitFor(30s);
   node.restart(false, false);
   CHECK(!std::filesystem::exists(node.record));
   CHECK(!node.a()._record_applied);
   CHECK(!node.a()._saved_record);
   // Time passes before it finds a peer; the wait counts from the start
   node.pass(4s);
   CHECK(!std::filesystem::exists(node.record));
   node.connectSpare();
   REQUIRE(node.a().chain().get_head_state()->blockId() != Checksum256{});
   REQUIRE(node.a().is_producer());
   CHECK(node.a()._record_applied);
   REQUIRE(node.waiting());
   CHECK(*node.a()._abstain_until - node.a()._record_now() == 26s);
   CHECK(!node.a()._saved_record);
   CHECK(!std::filesystem::exists(node.record));
   // The block that conflicts with the one it prepared in its earlier life
   node.connect();
   node.othersEnterView(5);
   node.send(block2);
   REQUIRE(node.a().chain().get_state(block2.id()) != nullptr);
   CHECK(!node.prepared(block2.id()));
   CHECK(!node.a()._saved_record);
   node.pass(27s);
   CHECK(!node.waiting());
   CHECK(peek(node.record).find(scriptProducer("a")) != nullptr);

   // A record file from before any chain (an earlier build wrote one at
   // the first start on an empty database) changes nothing: what it says
   // of the chain to come is not known
   std::filesystem::remove(node.record);
   {
      auto store = peek(node.record);
      store.store(ConsensusRecord{.producer = scriptProducer("a")});
      REQUIRE(store.chainId() == Checksum256{});
   }
   node.restart(false, false);
   CHECK(!node.a()._saved_record);
   node.connectSpare();
   REQUIRE(node.a().is_producer());
   CHECK(node.waiting());
   CHECK(!node.a()._saved_record);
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
   std::vector<std::chrono::steady_clock::duration> waits;
   for (int i = 0; i < 6; ++i)
   {
      std::filesystem::remove(node.record);
      node.restart();
      REQUIRE(node.waiting());
      auto wait = *node.a()._abstain_until - node.a()._record_now();
      CHECK(wait >= 300s);
      CHECK(wait <= 600s);
      waits.push_back(wait);
   }
   CHECK(std::ranges::any_of(waits, [&](auto w) { return w != waits[0]; }));

   // With the draw and the bounds chosen: the wait is the draw between
   // the bounds, nothing is signed before it is over, and then a record
   // is started and the producer signs
   std::filesystem::remove(node.record);
   std::vector<std::pair<std::chrono::milliseconds, std::chrono::milliseconds>> asked;
   node.configure = [&](node_type& n)
   {
      n._missing_record_wait_min = 5s;
      n._missing_record_wait_max = 10s;
      n._draw_record_wait        = [&](auto min, auto max)
      {
         asked.push_back({min, max});
         return min + (max - min) / 4;
      };
   };
   node.restart(true, false);
   REQUIRE(asked == std::vector{std::pair{std::chrono::milliseconds{5000},
                                          std::chrono::milliseconds{10000}}});
   REQUIRE(node.waiting());
   CHECK(*node.a()._abstain_until - node.a()._record_now() == 6250ms);
   node.connect();
   auto block2 = makeBlock(node.headState(), "b", 9);
   auto block3 = makeBlock(block2, "b", 9);
   node.othersEnterView(9);
   node.send(block2);
   CHECK(node.head().blockId == block2.id());
   CHECK(!node.prepared(block2.id()));
   CHECK(!std::filesystem::exists(node.record));
   node.pass(6s);
   REQUIRE(node.waiting());
   node.send(makePrepare(block2, "b"));
   CHECK(!node.prepared(block2.id()));
   node.pass(1s);
   // (one draw for the name: it was not asked again)
   CHECK(asked.size() == 1);
   CHECK(!node.waiting());
   node.send(block3);
   CHECK(node.prepared(block3.id()));
   CHECK(peek(node.record).find(scriptProducer("a")) != nullptr);
}

// The wait is measured on a steady clock. The clock of the node's timers
// is the wall clock in psinode, and that can be stepped: forward by an
// operator or a time service, by any amount.
TEST_CASE("a step of the wall clock does not end the wait", "[bft][record]")
{
   TEST_START(logger);
   BftRestart node;
   std::filesystem::remove(node.record);
   // A steady clock of the test's own; the mock clock is the wall clock
   auto steady    = std::make_shared<std::chrono::steady_clock::time_point>();
   *steady        = std::chrono::steady_clock::time_point{1000s};
   node.configure = [steady](node_type& n)
   {
      n._record_now = [steady] { return *steady; };
      n._missing_record_wait_min = 300s;
      n._missing_record_wait_max = 300s;
      n._draw_record_wait        = [](auto min, auto) { return min; };
   };
   node.restart();
   REQUIRE(node.waiting());
   CHECK(*node.a()._abstain_until == *steady + 300s);
   // The wall clock jumps a day ahead; a second passes
   mock_clock::stall(24h);
   *steady += 1s;
   node.pass(2s);
   CHECK(node.waiting());
   auto block1 = makeBlock(node.headState(), "b", 9);
   node.othersEnterView(9);
   node.send(block1);
   REQUIRE(node.head().blockId == block1.id());
   CHECK(!node.prepared(block1.id()));
   CHECK(!node.a()._saved_record);
   // The time passes on the steady clock: the wait is over, although the
   // wall clock has hardly moved since
   *steady += 300s;
   node.pass(2s);
   CHECK(!node.waiting());
   CHECK(!!node.a()._saved_record);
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
   REQUIRE(node.waiting());
   // (as psinode --skip-consensus-record-wait sets it before the node is
   // given its name)
   node.configure = [](node_type& n) { n._skip_record_wait = true; };
   node.restart();
   CHECK(!node.waiting());
   CHECK(!!node.a()._saved_record);
   auto block2 = makeBlock(node.headState(), "b", 9);
   node.othersEnterView(9);
   node.send(block2);
   CHECK(node.prepared(block2.id()));

   // With a record there is nothing to skip: the record holds
   node.restart(true, false);
   CHECK(!node.waiting());
   CHECK(node.a().current_term == 9);
   CHECK(orderToXid(node.a().best_confirm).id() == block2.id());
   node.connect();
   auto block3 = makeSibling(block2);
   node.enterView(9);
   node.send(block3);
   CHECK(!node.prepared(block3.id()));
}

// A name the node is given while it runs. The wait counts from that
// moment, however long the process has been up: a standby that takes over
// the name of a producer whose machine has just died must wait out what
// that producer signed seconds ago. And the operator's word at the start
// was about the name the node was started with.
TEST_CASE("a name taken while the node runs waits from then", "[bft][record]")
{
   TEST_START(logger);
   BftRestart node;
   // Started with the override, as "a", which has its record
   node.configure = [](node_type& n) { n._skip_record_wait = true; };
   node.restart();
   REQUIRE(!node.waiting());
   // The process has been up for longer than any wait
   node.pass(601s);
   auto view = node.a().current_term;
   std::vector<std::pair<std::chrono::milliseconds, std::chrono::milliseconds>> asked;
   node.a()._draw_record_wait = [&](auto min, auto max)
   {
      asked.push_back({min, max});
      return min + 7s;
   };
   auto taken = node.a()._record_now();
   node.a().set_producer_id(scriptProducer("c"));
   node.pass(0s);
   REQUIRE(node.a().producer_name() == scriptProducer("c"));
   // A fresh wait, of the full length, from now
   REQUIRE(asked == std::vector{std::pair{std::chrono::milliseconds{300000},
                                          std::chrono::milliseconds{600000}}});
   REQUIRE(node.waiting());
   CHECK(*node.a()._abstain_until == taken + 307s);
   CHECK(!node.a()._saved_record);
   // It signs nothing as "c"
   // (a view whose leader is "b")
   view        = (view / 4 + 2) * 4 + 1;
   auto block1 = makeBlock(node.headState(), "b", view);
   for (auto producer : {"a", "b", "d"})
      node.send(makeViewChange(producer, view));
   REQUIRE(node.a().current_term == view);
   REQUIRE(node.a().is_term_ready());
   node.send(block1);
   REQUIRE(node.head().blockId == block1.id());
   CHECK(!node.prepared(block1.id()));
   CHECK(peek(node.record).find(scriptProducer("c")) == nullptr);
   node.pass(306s);
   CHECK(node.waiting());
   CHECK(peek(node.record).find(scriptProducer("c")) == nullptr);
   node.pass(2s);
   CHECK(!node.waiting());
   CHECK(peek(node.record).find(scriptProducer("c")) != nullptr);

   // Back to "a": its record is there, no wait
   node.a().set_producer_id(scriptProducer("a"));
   node.pass(0s);
   CHECK(!node.waiting());
   CHECK(asked.size() == 1);
}

// A producer that cannot record what it signs does not sign.
TEST_CASE("bft: no prepare without a record of it", "[bft][record]")
{
   TEST_START(logger);
   TempDir    dir{"psibase-consensus-record"};
   BftRestart node(dir.path / "missing" / "consensus-record");

   auto block1 = makeBlock(node.headState(), "b", 5);
   // (the view is ready without the node's own view change, which it
   // cannot record either)
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(makeViewChange("d", 5));
   REQUIRE(node.a().is_term_ready());
   node.send(block1);
   CHECK(node.head().blockId == block1.id());
   REQUIRE(node.a().can_prepare(node.a().chain().get_state(block1.id())));
   CHECK(!node.prepared(block1.id()));
   CHECK(!node.a()._saved_record);
}

// A block this producer confirmed that is at or below the last
// irreversible block binds it to nothing (bft.hpp is_confirmed_in_chain),
// whether or not the node can find the block. Here it cannot be on the
// irreversible chain at all: the leader of the view made two blocks at one
// height, the node prepared one, and the three others committed the other.
// (The case this was found in is a producer that loads a snapshot beyond
// the block it confirmed and has no block log behind it; these tests have
// no node that starts from a snapshot. Both take the same path: the
// confirmed block is not above the irreversible one and is not found.)
// The node must go on signing in the same view: nothing forces a view
// change in a network that makes progress.
TEST_CASE("bft: a confirmed block behind the irreversible block binds nothing", "[bft][record]")
{
   TEST_START(logger);
   BftRestart node;

   auto two    = makeSiblings(makeBlock(node.headState(), "b", 5));
   auto block1 = two.lesser;
   auto block2 = two.greater;
   node.enterView(5);
   node.send(block1);
   REQUIRE(node.prepared(block1.id()));
   REQUIRE(orderToXid(node.a().best_confirm).id() == block1.id());

   // The other three prepare the sibling. The node signs nothing for
   // it: the block it confirmed is not behind an irreversible block, and
   // the view is the same
   node.send(block2);
   for (auto producer : {"b", "c", "d"})
      node.send(makePrepare(block2, producer));
   CHECK(!node.prepared(block2.id()));
   CHECK(!node.committed(block2.id()));
   // and they commit it
   for (auto producer : {"b", "c", "d"})
      node.send(makeCommit(block2, producer));
   REQUIRE(node.head().blockId == block2.id());
   REQUIRE(node.a().chain().commit_index() == block2.info().header.blockNum);

   // The next block of the same view, on the irreversible one
   auto block3 = makeBlock(block2, "b", 5);
   node.send(block3);
   REQUIRE(node.head().blockId == block3.id());
   CHECK(node.prepared(block3.id()));
   node.send(makePrepare(block3, "b"));
   node.send(makePrepare(block3, "c"));
   CHECK(node.committed(block3.id()));

   // and after a restart, from the record
   node.restart();
   node.enterView(5);
   auto block4 = makeBlock(block3, "b", 5);
   node.send(block4);
   CHECK(node.prepared(block4.id()));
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

// A disk without room for the file. Not run with the others: it needs a
// file system that is full. On macOS, for example:
//   hdiutil create -size 1m -fs HFS+ -volname full /tmp/full.dmg
//   hdiutil attach /tmp/full.dmg -mountpoint /tmp/full
//   dd if=/dev/zero of=/tmp/full/fill bs=4096   (until it fails)
//   PSIBASE_TEST_FULL_DISK=/tmp/full test_consensus "[.record-full-disk]"
// The update that makes the file fails and says so; the process lives, and
// no file is left. (With a file that is only sized, ftruncate, the update
// "succeeds" and the process is killed by SIGBUS at the write into the
// mapped slot, if the disk has room for the header and none for the slots.
// Seen so on an APFS image; a volume as small as these can also refuse the
// rename, which is an error like the other.)
// ---------------------------------------------------------------------
// What a producer signed before, as its peers hold it (bft.hpp, cft.hpp)
// ---------------------------------------------------------------------
//
// The mock routing does not sign and does not verify (every claim is
// Claim{} and every signature is empty), so what these tests can say
// about "whose message is it" is what the node itself decides: the name,
// the key the message claims against the key the name has now
// (is_own_key), and whether the block is one the node has. A signature
// that does not verify never reaches the node (routing_base.hpp recv).

namespace
{
   // The node's own view change as it holds it (and as its peers do)
   SignedMessage<ViewChangeMessage> ownViewChangeOf(node_type& node)
   {
      auto idx = node.active_producers[0]->getIndex(scriptProducer("a"));
      REQUIRE(idx);
      auto& view = node.producer_views[0][*idx];
      REQUIRE(view.best_message);
      return *view.best_message;
   }
   template <typename M>
   SignedMessage<M> ownMessage(node_type& node, const std::vector<SignedMessage<M>>& messages)
   {
      for (const auto& msg : messages)
      {
         if (msg.data->producer().unpack() == node.producer_name())
            return msg;
      }
      FAIL("the node has not signed for the block");
      return {};
   }
   Claim otherKey()
   {
      return Claim{AccountNumber{"verify-sig"}, {1, 2, 3}};
   }
   // The producers of the chain with another key for "a", or without "a"
   std::shared_ptr<ProducerSet> producerSet(std::initializer_list<std::string_view> names,
                                            const Claim&                            keyOfA = {})
   {
      BftConsensus consensus;
      for (auto name : names)
         consensus.producers.push_back(
             Producer{scriptProducer(name), name == std::string_view{"a"} ? keyOfA : Claim{}});
      return std::make_shared<ProducerSet>(ConsensusData{consensus});
   }
   // Everything of the node that a message could have moved
   struct Promises
   {
      TermNum                    term;
      node_type::BlockOrder      confirm;
      node_type::BlockOrder      prepared;
      std::optional<ConsensusRecord> saved;
      std::uint64_t              writes;
      friend bool operator==(const Promises&, const Promises&) = default;
   };
   Promises promisesOf(node_type& node)
   {
      return {node.current_term, node.best_confirm, node.best_prepared, node._saved_record,
              node._consensus_record->writes()};
   }
}  // namespace

// S1. A view change is signed over its fields, and none of them names a
// chain. The producer announced view 6 while the others stayed in view 5,
// and then lost its disk: no record, no database. Its peers send its view
// change back. The view in it is not taken: the same message could come
// from another chain where the producer uses the same key. The block it
// names is taken when the node has the block and the prepares are a
// quorum for it.
TEST_CASE("bft: the view of an own view change is not taken, its prepared block is",
          "[bft][record][recall]")
{
   TEST_START(logger);
   BftRestart node;

   auto block1 = makeBlock(node.headState(), "b", 5);
   node.enterView(5);
   node.send(block1);
   node.send(makePrepare(block1, "b"));
   node.send(makePrepare(block1, "c"));
   REQUIRE(node.committed(block1.id()));
   // Its timer expires, the others' do not
   node.a().set_view(6);
   REQUIRE(node.a().current_term == 6);
   auto announced = ownViewChangeOf(node.a());
   REQUIRE(announced.data->term() == 6);
   REQUIRE(announced.data->best_prepared().unpack() == block1.id());
   REQUIRE(announced.data->prepares().unpack().size() == 3);

   std::filesystem::remove(node.record);
   node.waitFor(60s);
   // (the database is lost too: it has the chain again from the other
   // node, without block1)
   node.restart(false);
   REQUIRE(node.waiting());
   REQUIRE(node.a()._recall_open);
   REQUIRE(node.a().chain().get_state(block1.id()) == nullptr);
   node.othersEnterView(5);
   REQUIRE(node.a().current_term == 5);
   REQUIRE(orderToXid(node.a().best_prepared).id() == Checksum256{});

   // What its peers send it when it connects. The view is not entered,
   // and the block is not one it has.
   node.send(announced);
   CHECK(node.a().current_term == 5);
   CHECK(orderToXid(node.a().best_prepared).id() == Checksum256{});

   // The same key on another chain: a view far away, a prepared block
   // that this chain does not have, "prepares" for it
   {
      auto foreign = makeBlock(node.headState(), "c", 1'000'002);
      node.send(makeViewChange("a", 1'000'000, foreign.info(), {"b", "c", "d"}));
      CHECK(node.a().current_term == 5);
      CHECK(orderToXid(node.a().best_prepared).id() == Checksum256{});
      // and one that names no block at all
      node.send(makeViewChange("a", 2'000'000));
      CHECK(node.a().current_term == 5);
      // (In brackets: a tuple on the right of a Catch comparison does not
      // compile with libstdc++ 15, whose tuple comparison is asked whether the
      // decomposer is tuple-like.)
      CHECK((node.a().best_prepared == node_type::BlockOrder{}));
      CHECK((node.a().best_confirm == node_type::BlockOrder{}));
   }
   // (still nothing signed, nothing written)
   CHECK(!node.a()._saved_record);
   CHECK(!std::filesystem::exists(node.record));

   // The block arrives. The view change that named it was kept (the ones
   // from elsewhere did not push it out), and its prepares are a quorum
   // of the block's producers: the block is prepared, as if the prepares
   // had arrived one by one.
   REQUIRE(node.a()._recall_pending.size() == 2);
   node.send(block1);
   CHECK(node.a()._recall_pending.size() == 1);
   REQUIRE(node.a().chain().get_state(block1.id()) != nullptr);
   CHECK(orderToXid(node.a().best_prepared).id() == block1.id());
   CHECK(orderToTerm(node.a().best_prepared) == 5);
   CHECK(node.a().current_term == 5);
   CHECK(!node.a()._saved_record);

   node.pass(61s);
   REQUIRE(!node.waiting());
   CHECK(!node.a()._recall_open);
   // The first record: the view the node is in, and the prepared block
   // with its proof
   {
      auto store = peek(node.record);
      REQUIRE(store.find(scriptProducer("a")));
      CHECK(store.find(scriptProducer("a"))->term == node.a().current_term);
      CHECK(store.find(scriptProducer("a"))->term < 1000);
      CHECK(store.find(scriptProducer("a"))->bestPrepared.id == block1.id());
      CHECK(store.find(scriptProducer("a"))->prepares.size() == 3);
   }
   // and the view change it signs says no less than the one the others
   // hold, and is one they accept
   auto again = node.a().make_view_change();
   CHECK(again.best_prepared == block1.id());
   CHECK(again.best_prepared_term == 5);
   CHECK(again.prepares.size() == 3);
}

// S1. What the node does not have is not taken, however it is signed: a
// view change whose block is here but whose prepares are no quorum of
// that block's producers.
TEST_CASE("bft: an own view change without a quorum of prepares gives nothing",
          "[bft][record][recall]")
{
   TEST_START(logger);
   BftRestart node;
   auto       block1 = makeBlock(node.headState(), "b", 5);
   node.enterView(5);
   node.send(block1);

   std::filesystem::remove(node.record);
   node.waitFor(60s);
   node.restart();
   REQUIRE(node.waiting());
   REQUIRE(node.a().chain().get_state(block1.id()) != nullptr);
   auto before = promisesOf(node.a());
   // two prepares of four producers
   node.send(makeViewChange("a", 7, block1.info(), {"b", "c"}));
   CHECK(promisesOf(node.a()) == before);
   // three, one of them of a name that is no producer
   node.send(makeViewChange("a", 7, block1.info(), {"b", "c", "x"}));
   CHECK(promisesOf(node.a()) == before);
   // the block's view misnamed
   {
      auto wrong               = makeViewChange("a", 7, block1.info(), {"b", "c", "d"});
      wrong.best_prepared_term = 6;
      node.send(wrong);
      CHECK(promisesOf(node.a()) == before);
   }
   // a quorum
   node.send(makeViewChange("a", 7, block1.info(), {"b", "c", "d"}));
   CHECK(orderToXid(node.a().best_prepared).id() == block1.id());
   // (a quorum of prepares for a block of view 5 is what puts any node
   // in view 5, on_prepare; the 7 of the message is not used)
   CHECK(node.a().current_term == 5);
}

// S1 (a). A producer that has its record is told nothing by its own old
// messages: nothing moves and nothing is written, whatever they say.
TEST_CASE("bft: a producer that has its record takes nothing from its own old messages",
          "[bft][record][recall]")
{
   TEST_START(logger);
   BftRestart node;
   auto       root   = node.headState();
   auto       two    = makeSiblings(makeBlock(root, "b", 5));
   auto       block1 = two.lesser;
   node.enterView(5);
   node.send(block1);
   REQUIRE(node.prepared(block1.id()));
   // A block of a later view, and one beside block1, that the node has
   auto later   = makeBlock(root, "b", 9);
   auto sibling = two.greater;
   node.send(later);
   node.send(sibling);
   REQUIRE(node.a().chain().get_state(later.id()) != nullptr);
   REQUIRE(node.a().chain().get_state(sibling.id()) != nullptr);

   auto replay = [&]
   {
      auto before = promisesOf(node.a());
      // a view change of its own, of "another chain"
      node.send(makeViewChange("a", 1'000'000));
      // one that names a block with a quorum of prepares
      node.send(makeViewChange("a", 1'000'000, sibling.info(), {"b", "c", "d"}));
      // a prepare and a commit of its own for a block of a later view
      node.send(makePrepare(later, "a"));
      node.send(makeCommit(later, "a"));
      CHECK(promisesOf(node.a()) == before);
      CHECK(!node.a()._recall_open);
   };
   // while it runs
   replay();
   // and after a restart with its record
   node.restart();
   REQUIRE(!node.waiting());
   REQUIRE(!!node.a()._saved_record);
   node.send(later);
   node.send(sibling);
   replay();
}

// The key. A message under this producer's name is its own only if it
// claims the key the name has now.
TEST_CASE("bft: only messages under the producer's current key are its own",
          "[bft][record][recall]")
{
   TEST_START(logger);
   BftRestart node;
   auto       root   = node.headState();
   auto       block1 = makeBlock(root, "b", 5);
   node.enterView(5);
   node.send(block1);
   node.send(makePrepare(block1, "b"));
   node.send(makePrepare(block1, "c"));
   REQUIRE(node.committed(block1.id()));
   auto& signedFor  = node.a().confirmations.find(block1.id())->second;
   auto  ownPrepare = ownMessage(node.a(), signedFor.prepares);
   auto  ownCommit  = ownMessage(node.a(), signedFor.commits);
   auto  viewChange = makeViewChange("a", 7, block1.info(), {"a", "b", "c"});

   std::filesystem::remove(node.record);
   node.waitFor(600s);
   node.restart();
   REQUIRE(node.waiting());
   REQUIRE(node.a()._recall_open);
   auto* state = node.a().chain().get_state(block1.id());
   REQUIRE(state != nullptr);
   auto chainProducers = node.a().chain().getProducers();
   auto before         = promisesOf(node.a());

   CHECK(node.a().is_own_key(Claim{}));
   CHECK(!node.a().is_own_key(otherKey()));

   // A message it never signed: another producer's
   node.a().recall_own_confirm(state, scriptProducer("b"), Claim{});
   node.send(makePrepare(block1, "b"));
   node.send(makeViewChange("b", 7, block1.info(), {"b"}));
   CHECK((node.a().best_confirm == before.confirm));
   CHECK((node.a().best_prepared == before.prepared));
   // A wrong key under its name
   node.a().recall_own_confirm(state, scriptProducer("a"), otherKey());
   {
      auto wrong   = viewChange;
      wrong.signer = otherKey();
      node.send(wrong);
   }
   CHECK((node.a().best_confirm == before.confirm));
   CHECK((node.a().best_prepared == before.prepared));

   // The key was rotated, or the name was registered again under another
   // key: the chain has another key for "a" now. The prepare was signed
   // with the key the name had at the block (validate_producer accepts
   // it), which is not this producer's key.
   node.a().set_producers({producerSet({"a", "b", "c", "d"}, otherKey()), nullptr});
   REQUIRE(node.a().is_producer());
   CHECK(!node.a().is_own_key(Claim{}));
   CHECK(node.a().is_own_key(otherKey()));
   before = promisesOf(node.a());
   node.send(ownPrepare);
   node.send(ownCommit);
   node.send(viewChange);
   CHECK(promisesOf(node.a()) == before);

   // The name is no producer (yet): the head is an old one
   node.a().set_producers({producerSet({"b", "c", "d", "e"}), nullptr});
   REQUIRE(!node.a().is_producer());
   CHECK(!node.a().is_own_key(Claim{}));
   before = promisesOf(node.a());
   node.send(ownPrepare);
   node.send(ownCommit);
   node.send(viewChange);
   CHECK(promisesOf(node.a()) == before);

   // With the key the name has, they are its own
   node.a().set_producers(chainProducers);
   REQUIRE(node.a().is_own_key(Claim{}));
   node.send(ownPrepare);
   CHECK(orderToXid(node.a().best_confirm).id() == block1.id());
   CHECK(!node.a()._saved_record);
}

// Its own prepares and commits come back with the blocks. A prepare of
// its own for a block of a view above the one it is in puts it in that
// view, and the block is one it confirmed: it prepares no other block at
// that height in that view. (The block is this chain's: the node has it.)
TEST_CASE("bft: a producer without a record is bound by its own prepare and commit",
          "[bft][record][recall]")
{
   TEST_START(logger);
   BftRestart node;
   // (a node that has the chain and none of the view changes to come)
   node.addSpare();

   auto two    = makeSiblings(makeBlock(node.headState(), "b", 5));
   auto block1 = two.lesser;
   auto block2 = two.greater;
   node.enterView(5);
   node.send(block1);
   node.send(makePrepare(block1, "b"));
   node.send(makePrepare(block1, "c"));
   REQUIRE(node.committed(block1.id()));
   auto& signedFor  = node.a().confirmations.find(block1.id())->second;
   auto  ownPrepare = ownMessage(node.a(), signedFor.prepares);
   auto  ownCommit  = ownMessage(node.a(), signedFor.commits);

   std::filesystem::remove(node.record);
   // (shorter than the timeout of a view, 10 s: the view is still 5 when
   // the wait is over)
   node.waitFor(8s);
   // It comes back connected to the spare only, which has no view
   // change of view 5 to give it
   node.restart(false, false);
   node.connectSpare();
   node.via = 2;
   REQUIRE(node.waiting());
   REQUIRE(node.a().current_term < 5);
   // A prepare for a block the node does not have is not looked at
   node.send(ownPrepare);
   CHECK(node.a().current_term < 5);
   CHECK(orderToXid(node.a().best_confirm).id() == Checksum256{});
   // The block, and with it what was signed for it (post_send_block).
   // The node is not in view 5: it does not come to prepare the block
   // itself.
   node.send(block1);
   REQUIRE(node.a().chain().get_state(block1.id()) != nullptr);
   REQUIRE(orderToXid(node.a().best_confirm).id() == Checksum256{});
   node.send(ownPrepare);
   CHECK(node.a().current_term == 5);
   CHECK(orderToXid(node.a().best_confirm).id() == block1.id());
   CHECK(orderToXid(node.a().best_prepared).id() == Checksum256{});
   // L2. A commit of its own says that it had seen the block prepared,
   // but the node has no prepares to show for it: best_prepared is not
   // raised from the commit
   node.send(ownCommit);
   CHECK(orderToXid(node.a().best_prepared).id() == Checksum256{});
   CHECK(!node.a()._saved_record);

   node.othersEnterView(5);
   node.pass(9s);
   REQUIRE(!node.waiting());
   REQUIRE(node.a().current_term == 5);
   REQUIRE(node.a().is_term_ready());
   {
      auto store = peek(node.record);
      REQUIRE(store.find(scriptProducer("a")));
      CHECK(store.find(scriptProducer("a"))->term == 5);
      CHECK(store.find(scriptProducer("a"))->bestConfirm.id == block1.id());
   }
   // The leader's other block at that height in view 5
   node.send(block2);
   node.send(makePrepare(block2, "b"));
   node.send(makePrepare(block2, "c"));
   node.send(makePrepare(block2, "d"));
   CHECK(!node.prepared(block2.id()));
   CHECK(!node.committed(block2.id()));

   // After the wait it has signed and has its record: its old messages
   // tell it nothing more
   auto later = makeBlock(node.headState(), "b", 9);
   node.send(later);
   auto before = promisesOf(node.a());
   node.send(makePrepare(later, "a"));
   node.send(makeViewChange("a", 1'000'000));
   CHECK(promisesOf(node.a()) == before);
}

// L2. Only its commit came back, and then it leads a view. Its view
// change must be one the others accept: it names a block only with a
// quorum of prepares.
TEST_CASE("bft: a producer told of its commit only can lead the next view",
          "[bft][record][recall]")
{
   TEST_START(logger);
   BftRestart node;
   node.addSpare();

   auto block1 = makeBlock(node.headState(), "b", 5);
   node.enterView(5);
   node.send(block1);
   node.send(makePrepare(block1, "b"));
   node.send(makePrepare(block1, "c"));
   REQUIRE(node.committed(block1.id()));
   auto ownCommit =
       ownMessage(node.a(), node.a().confirmations.find(block1.id())->second.commits);

   std::filesystem::remove(node.record);
   node.waitFor(8s);
   node.restart(false, false);
   node.connectSpare();
   node.via = 2;
   REQUIRE(node.waiting());
   node.send(block1);
   node.send(ownCommit);
   CHECK(orderToXid(node.a().best_confirm).id() == block1.id());
   CHECK(node.a().current_term == 5);

   // View 8 is its own (8 % 4 == 0)
   for (auto producer : {"b", "c", "d"})
      node.send(makeViewChange(producer, 8));
   REQUIRE(node.a().current_term == 8);
   node.pass(9s);
   REQUIRE(!node.waiting());
   REQUIRE(node.a().current_term == 8);
   REQUIRE(node.a().is_leader());
   auto mine = ownViewChangeOf(node.a());
   REQUIRE(mine.data->term() == 8);
   // What it names, the others can check
   if (mine.data->best_prepared().unpack() != Checksum256{})
   {
      auto* state = node.a().chain().get_state(mine.data->best_prepared());
      REQUIRE(state != nullptr);
      node_type::view_info info{8, mine};
      CHECK(node.a().validate_view_change(state, info));
   }
   CHECK(node.a().is_term_ready());
   CHECK(node.a()._state == node_type::producer_state::leader);
}

// A prepare of its own for a block of a fork that the chain left is
// replayed. It binds the producer in that view, as its record would
// have; the chain goes on in the next view, and so does the producer.
TEST_CASE("bft: an own prepare for an abandoned fork does not stop the producer",
          "[bft][record][recall]")
{
   TEST_START(logger);
   BftRestart node;
   node.addSpare();

   auto root   = node.headState();
   auto two    = makeSiblings(makeBlock(root, "b", 5));
   auto block1 = two.lesser;
   auto block2 = two.greater;
   node.enterView(5);
   node.send(block1);
   REQUIRE(node.prepared(block1.id()));
   auto ownPrepare =
       ownMessage(node.a(), node.a().confirmations.find(block1.id())->second.prepares);
   // The chain left block1: view 6 starts from the block before it
   auto block3 = makeBlock(root, "c", 6);

   std::filesystem::remove(node.record);
   node.waitFor(8s);
   node.restart(false, false);
   node.connectSpare();
   node.via = 2;
   REQUIRE(node.waiting());
   node.send(block1);
   node.send(ownPrepare);
   REQUIRE(orderToXid(node.a().best_confirm).id() == block1.id());
   REQUIRE(node.a().current_term == 5);
   node.othersEnterView(5);
   node.pass(9s);
   REQUIRE(!node.waiting());
   // In view 5 it prepares nothing beside block1
   node.send(block2);
   node.send(makePrepare(block2, "b"));
   node.send(makePrepare(block2, "c"));
   node.send(makePrepare(block2, "d"));
   CHECK(!node.prepared(block2.id()));
   CHECK(!node.committed(block2.id()));
   // In view 6 the chain goes on from the block before, and it takes part
   node.othersEnterView(6);
   node.send(block3);
   CHECK(node.prepared(block3.id()));
   node.send(makePrepare(block3, "c"));
   node.send(makePrepare(block3, "d"));
   CHECK(node.committed(block3.id()));
   auto block4 = makeBlock(block3, "c", 6);
   node.send(block4);
   CHECK(node.prepared(block4.id()));
}

// S2. The wait counts from when the name was taken. A node that syncs
// from an old state can be past it before it knows that it is a producer
// with the key it holds, and what its peers sent it when it connected
// was not its own to it then. Its first signature waits for the answers
// to the question it puts when it becomes a producer; without that it
// would sign a view change that names a worse block than the one its
// peers hold, and theirs would be replaced by it.
TEST_CASE("bft: the first signature of a producer without a record waits for its peers' answers",
          "[bft][record][recall]")
{
   TEST_START(logger);
   BftRestart node;
   auto&      main = node.nodes[1];
   auto ownViewAtMain = [&]
   {
      auto idx = main.active_producers[0]->getIndex(scriptProducer("a"));
      REQUIRE(idx);
      REQUIRE(main.producer_views[0][*idx].best_message);
      return *main.producer_views[0][*idx].best_message;
   };

   auto block1 = makeBlock(node.headState(), "b", 5);
   node.enterView(5);
   node.send(block1);
   node.send(makePrepare(block1, "b"));
   node.send(makePrepare(block1, "c"));
   REQUIRE(node.committed(block1.id()));
   node.a().set_view(6);
   node.pass(1s);
   REQUIRE(ownViewAtMain().data->term() == 6);
   REQUIRE(ownViewAtMain().data->best_prepared().unpack() == block1.id());

   std::filesystem::remove(node.record);
   node.waitFor(8s);
   // (shorter than the timeout of a view, 10 s: the view is still 6 when
   // the time is over)
   node.answerTime = 6s;
   // It starts on a state in which its name is no producer
   node.restart(true, false);
   auto chainProducers = node.a().chain().getProducers();
   node.a().set_producers({producerSet({"b", "c", "d", "e"}), nullptr});
   REQUIRE(!node.a().is_producer());
   // and its peer sends what it holds, its own view change among it
   node.connect();
   node.pass(1s);
   CHECK(orderToXid(node.a().best_prepared).id() == Checksum256{});
   // The wait ends while it is still no producer: nothing is stored for
   // a name that is none, and what it signed before stays a question
   node.pass(9s);
   REQUIRE(!node.waiting());
   CHECK(!node.a()._saved_record);
   CHECK(!std::filesystem::exists(node.record));
   CHECK(node.a()._recall_open);
   auto written = node.a()._consensus_record->writes();
   node.pass(30s);

   // It reaches the state in which it is a producer, with its key. It
   // asks, and does not sign before the answers have had their time.
   node.a().set_producers(chainProducers);
   REQUIRE(node.a().is_producer());
   REQUIRE(node.a()._recall_open);
   REQUIRE(node.a().record_held());
   CHECK(!node.a().may_sign_now());
   CHECK(node.a().state_checksum_signer() == AccountNumber{});
   node.ctx.poll();
   node.ctx.restart();
   // The answer: its own view change, with the block it had named
   CHECK(orderToXid(node.a().best_prepared).id() == block1.id());
   CHECK(node.a()._consensus_record->writes() == written);
   node.othersEnterView(6);
   node.pass(4s);
   CHECK(node.a().record_held());
   CHECK(node.a()._consensus_record->writes() == written);
   CHECK(ownViewAtMain().data->best_prepared().unpack() == block1.id());

   // The time is a bound, whoever answered
   node.pass(3s);
   CHECK(!node.a().record_held());
   CHECK(!node.a()._recall_open);
   CHECK(node.a().may_sign_now());
   REQUIRE(node.a().current_term == 6);
   CHECK(!node.a().is_view_outdated());
   // What it signed names the block, and its peer still holds a view
   // change of it that does
   auto mine = ownViewChangeOf(node.a());
   CHECK(mine.data->term() == 6);
   CHECK(mine.data->best_prepared().unpack() == block1.id());
   CHECK(ownViewAtMain().data->best_prepared().unpack() == block1.id());
   CHECK(node.a()._saved_record->bestPrepared.id == block1.id());
}

// S2. The answer names a block that the node does not have yet: it is
// still syncing. Its first signature waits for the block, so that what it
// signs names it; and for a block that never comes, a bounded time.
TEST_CASE("bft: the first signature waits for the block the producer's view change named",
          "[bft][record][recall]")
{
   TEST_START(logger);
   BftRestart node;
   auto       two     = makeSiblings(makeBlock(node.headState(), "b", 5));
   auto       block1  = two.lesser;
   auto       sibling = two.greater;
   node.enterView(5);
   node.send(block1);
   node.send(makePrepare(block1, "b"));
   node.send(makePrepare(block1, "c"));
   REQUIRE(node.committed(block1.id()));
   node.a().set_view(6);
   node.pass(1s);
   auto announced = ownViewChangeOf(node.a());
   REQUIRE(announced.data->best_prepared().unpack() == block1.id());

   std::filesystem::remove(node.record);
   node.waitFor(2s);
   node.answerTime = 1s;
   node.syncTime   = 5s;
   // The database is lost too. Its peer has the chain without block1, and
   // the producer's view change
   node.restart(false);
   REQUIRE(node.waiting());
   REQUIRE(node.a().chain().get_state(block1.id()) == nullptr);
   node.send(announced);
   REQUIRE(node.a()._recall_pending.contains(block1.id()));
   // The wait and the answers' time are over; the block is not here
   node.pass(3s);
   CHECK(node.a().record_held());
   CHECK(!node.a()._saved_record);
   CHECK(!node.a().may_sign_now());
   // It arrives
   node.send(block1);
   CHECK(orderToXid(node.a().best_prepared).id() == block1.id());
   CHECK(!node.a().record_held());
   node.pass(1s);
   REQUIRE(!!node.a()._saved_record);
   CHECK(node.a()._saved_record->bestPrepared.id == block1.id());
   CHECK(node.a().make_view_change().best_prepared == block1.id());

   // A block that never comes (the view change is of another chain): the
   // time is bounded
   std::filesystem::remove(node.record);
   node.restart(false);
   REQUIRE(node.waiting());
   auto foreign = makeBlock(node.headState(), "c", 1'000'002);
   node.send(makeViewChange("a", 1'000'000, foreign.info(), {"b", "c", "d"}));
   // (its peer has also sent its view change that names block1 again,
   // which this database does not have either)
   REQUIRE(node.a()._recall_pending.contains(foreign.id()));
   node.pass(3s);
   CHECK(node.a().record_held());
   node.pass(2s);
   CHECK(node.a().record_held());
   CHECK(!node.a()._saved_record);
   node.pass(2s);
   CHECK(!node.a().record_held());
   CHECK(!!node.a()._saved_record);
   CHECK(node.a().current_term < 1000);

   // And when the chain has reached the height without it, nothing waits
   std::filesystem::remove(node.record);
   node.syncTime = 600s;
   node.restart(false);
   REQUIRE(node.waiting());
   node.send(makeViewChange("a", 1'000'000, sibling.info(), {"b", "c", "d"}));
   REQUIRE(node.a()._recall_pending.contains(sibling.id()));
   node.pass(3s);
   CHECK(node.a().record_held());
   node.send(block1);
   node.pass(1s);
   CHECK(!node.a().record_held());
   CHECK(!!node.a()._saved_record);
}

// S2, the bound. Nobody answers (there is no peer): the producer signs
// when the time is over, and not before.
TEST_CASE("bft: peers that do not answer do not silence a producer without a record",
          "[bft][record][recall]")
{
   TEST_START(logger);
   BftRestart node;
   std::filesystem::remove(node.record);
   node.waitFor(2s);
   node.answerTime = 10s;
   node.restart(true, false);
   REQUIRE(node.waiting());
   node.pass(3s);
   // the wait is over, the answers are not
   CHECK(node.a().record_held());
   CHECK(!node.a()._saved_record);
   CHECK(!node.a().may_sign_now());
   node.pass(6s);
   CHECK(node.a().record_held());
   CHECK(!node.a()._saved_record);
   node.pass(2s);
   CHECK(!node.a().record_held());
   CHECK(!node.waiting());
   CHECK(!!node.a()._saved_record);
   CHECK(!node.a()._recall_open);
   CHECK(node.a().may_sign_now());
   // The operator's word ends both
   std::filesystem::remove(node.record);
   node.configure = [](node_type& n)
   {
      n._skip_record_wait   = true;
      n._recall_answer_time = 10s;
   };
   node.restart(true, false);
   CHECK(!node.waiting());
   CHECK(!node.a()._recall_open);
   CHECK(!node.a().record_held());
   CHECK(!!node.a()._saved_record);
}

// L1. An answer to a request for votes carries the voter's term, not the
// term of the request. The producer asked in one term and is answered
// from the next, where the voter has voted for another candidate. It has
// not voted in that term: the other candidate gets its vote.
TEST_CASE("cft: an answer from another term is no vote of the producer's own", "[cft][record]")
{
   TEST_START(logger);
   RestartNode<CftConsensus> node({"a", "b", "c"});
   AccountNumber             a{"a"};
   AccountNumber             c{"c"};
   auto                      head = node.head();
   // Nobody answers, so the node asks for votes when its timer expires
   node.disconnect();
   runFor(node.ctx, 7s);
   node.connect();
   auto asked = node.a().current_term;
   REQUIRE(asked > head.header.term);
   REQUIRE(node.a().voted_for == a);
   REQUIRE(node.a()._state == node_type::producer_state::candidate);
   head = node.head();

   // b is in the next term, has voted for c there, and refuses
   node.send(RequestVoteResponse{.term         = asked + 1,
                                 .candidate_id = a,
                                 .voter_id     = AccountNumber{"b"},
                                 .vote_granted = false,
                                 .signer       = Claim{}});
   CHECK(node.a().current_term == asked + 1);
   CHECK(node.a().voted_for == AccountNumber{});
   CHECK(node.a()._state == node_type::producer_state::follower);
   // c asks in that term
   node.send(RequestVoteRequest{asked + 1, c, head.header.blockNum, head.header.term, Claim{}});
   CHECK(node.a().current_term == asked + 1);
   CHECK(node.a().voted_for == c);
   {
      auto store = peek(node.record);
      REQUIRE(store.find(a));
      CHECK(store.find(a)->term == asked + 1);
      CHECK(store.find(a)->votedFor == c);
   }

   // A producer without a record learns nothing from such an answer
   // either: it is in the term, and has not voted in it
   std::filesystem::remove(node.record);
   node.waitFor(600s);
   node.restart();
   REQUIRE(node.waiting());
   auto term = node.a().current_term + 3;
   node.send(RequestVoteResponse{.term         = term,
                                 .candidate_id = a,
                                 .voter_id     = AccountNumber{"b"},
                                 .vote_granted = true,
                                 .signer       = Claim{}});
   CHECK(node.a().current_term == term);
   CHECK(node.a().voted_for == AccountNumber{});
   CHECK(node.a()._state == node_type::producer_state::follower);
   node.endWait();
   head = node.head();
   node.send(RequestVoteRequest{term, c, head.header.blockNum, head.header.term, Claim{}});
   CHECK(node.a().voted_for == c);
}

// A producer whose database is older than its record has a best prepared
// block that it does not have, and a commit of a block outside its best
// chain cannot be compared with it by walking back. That is still the
// failure of consensus: the block that conflicts with the prepared one
// looks exactly like this. (A commit of an ancestor of the prepared block
// looks like it too, and is a false alarm: telling the two apart takes a
// deferred check, bft.hpp verify_commit.)
namespace
{
   // "a" has prepared `tip` (view 6), a child of `parent` (view 5), has
   // lost its database and kept its record, and has both `parent` and a
   // block beside it again from its peer.
   struct PreparedBlockLost : BftRestart
   {
      // parentPreferred: fork choice prefers `parent` of the two blocks
      // at its height, so that the one outside the best chain is the
      // block that conflicts with `tip`
      explicit PreparedBlockLost(bool parentPreferred)
      {
         addSpare();
         auto two    = makeSiblings(makeBlock(headState(), "b", 5));
         auto first  = two.lesser;
         auto second = two.greater;
         parent      = parentPreferred ? second : first;
         beside      = parentPreferred ? first : second;
         enterView(5);
         send(parent);
         send(makePrepare(parent, "b"));
         send(makePrepare(parent, "c"));
         REQUIRE(committed(parent.id()));
         tip = makeBlock(parent, "c", 6);
         othersEnterView(6);
         send(tip);
         send(makePrepare(tip, "c"));
         send(makePrepare(tip, "d"));
         REQUIRE(orderToXid(a().best_prepared).id() == tip.id());
         lose();
      }
      // The database is lost, the record is not: it knows `tip` by name
      void lose()
      {
         if (via == 2)
         {
            NodeSet<node_type>::adjust_connection(nodes[0], nodes[2], false, {});
            ctx.poll();
            ctx.restart();
         }
         via = 1;
         restart(false, false);
         connectSpare();
         via = 2;
         REQUIRE(orderToXid(a().best_prepared).id() == tip.id());
         REQUIRE(a().chain().get_state(tip.id()) == nullptr);
         send(beside);
         send(parent);
         REQUIRE(a().chain().get_state(parent.id()) != nullptr);
         REQUIRE(a().chain().get_state(beside.id()) != nullptr);
      }
      TestBlock parent, beside, tip;
   };
}  // namespace

TEST_CASE("bft: a commit beside a prepared block that the node does not have is a consensus failure",
          "[bft][record][recall]")
{
   TEST_START(logger);
   PreparedBlockLost node{true};
   // `beside` is outside the best chain, and it conflicts with the
   // prepared block: a quorum that commits it has committed against a
   // quorum of prepares
   auto* outside = node.a().chain().get_state(node.beside.id());
   REQUIRE(!node.a().chain().in_best_chain(outside->xid()));
   REQUIRE((outside->order() < node.a().best_prepared));
   CHECK_THROWS_AS(node.a().verify_commit(outside), consensus_failure);

   // The same through the messages: the commits of a quorum (on_commit)
   node.send(makeCommit(node.beside, "b"));
   node.send(makeCommit(node.beside, "c"));
   CHECK_THROWS_AS(node.send(makeCommit(node.beside, "d")), consensus_failure);
   node.ctx.restart();

   // and through a later block that carries the proof of the commit
   // (validate_aux_consensus_data)
   node.lose();
   BlockConfirm proof{
       node.beside.info().header.blockNum,
       {{scriptProducer("b"), {}}, {scriptProducer("c"), {}}, {scriptProducer("d"), {}}},
       std::nullopt};
   auto         next = makeBlock(node.beside, "b", 5, proof);
   CHECK_THROWS_AS(node.send(next), consensus_failure);
   node.ctx.restart();
   // (the block that brought it is not kept)
   CHECK(node.a().chain().get_state(next.id()) == nullptr);
}

// The other way round: the block outside the best chain is the parent of
// the prepared block. Nothing is wrong on this chain, and the node cannot
// tell: it raises the failure all the same. This is the false alarm that
// a deferred check would remove (bft.hpp verify_commit); it is kept
// because the alternative, saying nothing, also says nothing in the case
// above.
TEST_CASE("bft: a commit of a block the node cannot place under its prepared block is a failure too",
          "[bft][record][recall]")
{
   TEST_START(logger);
   PreparedBlockLost node{false};
   auto* outside = node.a().chain().get_state(node.parent.id());
   auto* inside  = node.a().chain().get_state(node.beside.id());
   REQUIRE(!node.a().chain().in_best_chain(outside->xid()));
   REQUIRE((outside->order() < node.a().best_prepared));
   CHECK_THROWS_AS(node.a().verify_commit(outside), consensus_failure);
   // With the prepared block at hand the check is what it always was
   node.a().best_prepared = inside->order();
   REQUIRE((outside->order() < node.a().best_prepared));
   CHECK_THROWS_AS(node.a().verify_commit(outside), consensus_failure);
   CHECK_NOTHROW(node.a().verify_commit(inside));
}

// F1. The wait of a name that is no producer ends, and the process is
// restarted before the chain makes it one. The record on disk cannot say
// "written while the question was open", so there is none yet: the next
// life waits again, asks again, and gives its peers their time.
TEST_CASE("bft: a restart before the name is a producer leaves the question open",
          "[bft][record][recall]")
{
   TEST_START(logger);
   BftRestart node;
   auto       stored = [&]
   {
      return std::filesystem::exists(node.record) &&
             peek(node.record).find(scriptProducer("a")) != nullptr;
   };
   auto notYetProducer = [&]
   {
      node.a().set_producers({producerSet({"b", "c", "d", "e"}), nullptr});
      REQUIRE(!node.a().is_producer());
   };
   std::filesystem::remove(node.record);
   node.waitFor(8s);
   node.answerTime = 6s;
   // It syncs from a state in which its name is no producer
   node.restart(true, false);
   auto chainProducers = node.a().chain().getProducers();
   notYetProducer();
   REQUIRE(node.waiting());
   node.pass(9s);
   REQUIRE(!node.waiting());
   CHECK(node.a()._recall_open);
   CHECK(!node.a()._saved_record);
   CHECK(!stored());

   // The process is restarted here. No record: it waits, and what it
   // signed before is a question again
   node.restart(true, false);
   notYetProducer();
   CHECK(node.waiting());
   CHECK(node.a()._recall_open);
   CHECK(!node.a()._saved_record);
   node.pass(9s);
   REQUIRE(!node.waiting());
   CHECK(!stored());

   // The chain makes it a producer: it asks, and does not sign before
   // the answers have had their time
   node.a().set_producers(chainProducers);
   REQUIRE(node.a().is_producer());
   CHECK(node.a()._recall_open);
   CHECK(node.a().record_held());
   CHECK(!node.a().may_sign_now());
   node.pass(4s);
   CHECK(node.a().record_held());
   CHECK(!stored());
   node.pass(3s);
   CHECK(!node.a().record_held());
   CHECK(!node.a()._recall_open);
   CHECK(node.a().may_sign_now());
   CHECK(stored());

   // It has signed as a producer: this record says so, and the next
   // start neither waits nor asks
   node.restart(true, false);
   CHECK(!node.waiting());
   CHECK(!node.a()._recall_open);
   CHECK(!node.a().record_held());
   CHECK(!!node.a()._saved_record);
}

// F4. The question is closed by the record that was stored, not by the
// attempt: after a write that failed nothing is signed, and what the
// peers send is still taken.
TEST_CASE("bft: a record that cannot be written does not close the question",
          "[bft][record][recall]")
{
   TEST_START(logger);
   TempDir                   dir{"psibase-consensus-record"};
   RestartNode<BftConsensus> node({"a", "b", "c", "d"},
                                  dir.path / "missing" / "consensus-record");
   node.waitFor(2s);
   node.restart(true, false);
   REQUIRE(node.waiting());
   REQUIRE(node.a()._recall_open);
   node.pass(3s);
   // The wait is over, and the save failed
   CHECK(!node.a().save_consensus_record());
   CHECK(node.a()._record_failed);
   CHECK(node.a()._recall_open);
   CHECK(!node.a().may_sign_now());
   // The file can be written again
   std::filesystem::create_directories(dir.path / "missing");
   CHECK(node.a().save_consensus_record());
   CHECK(!node.a()._recall_open);
   CHECK(!!node.a()._saved_record);
   CHECK(node.a().may_sign_now());
}

// F3. The time for the answers starts again only when the node becomes a
// producer of a set it was not a producer of. set_producers is also
// called when nothing of the kind happened (a fork switch to a head with
// the same producers, and every call during joint consensus asks for the
// views again): the question is put again, the time that runs is not
// touched.
TEST_CASE("bft: asking again does not start the time for the answers again",
          "[bft][record][recall]")
{
   TEST_START(logger);
   BftRestart node;
   std::filesystem::remove(node.record);
   node.waitFor(2s);
   node.answerTime = 6s;
   node.syncTime   = 4s;
   node.restart(true, false);
   REQUIRE(node.a()._recall_open);
   REQUIRE(!!node.a()._recall_asked);
   auto asked = *node.a()._recall_asked;
   node.pass(3s);
   REQUIRE(node.a().record_held());

   // Another head with the same producers (another object, the same
   // names and keys)
   auto same = producerSet({"a", "b", "c", "d"});
   node.a().set_producers({same, nullptr});
   REQUIRE(node.a().is_producer());
   CHECK(*node.a()._recall_asked == asked);
   CHECK(node.a()._recall_spent == 0s);

   // Joint consensus begins, and the node is a producer of the next
   // set: that is a set it was not in, and its peers get their time
   auto next = producerSet({"a", "b", "c", "e"});
   node.a().set_producers({same, next});
   REQUIRE(!!node.a()._recall_asked);
   auto askedAgain = *node.a()._recall_asked;
   CHECK(askedAgain == asked + 3s);
   CHECK(node.a()._recall_spent == 3s);
   // While it lasts, every call asks again (bft.hpp set_producers, the
   // condition on the second set), and none of them moves the time
   for (int i = 0; i < 5; ++i)
   {
      node.pass(1s);
      node.a().set_producers({same, next});
      REQUIRE(!!node.a()._recall_asked);
      CHECK(*node.a()._recall_asked == askedAgain);
      CHECK(node.a().record_held());
   }
   // (8 s after the start; the answers' time ends at 9 s)
   CHECK(!node.a()._saved_record);
   // The end of joint consensus leaves it in a set it was in already
   node.a().set_producers({next, nullptr});
   CHECK(*node.a()._recall_asked == askedAgain);
   node.pass(2s);
   CHECK(!node.a().record_held());
   CHECK(!node.a()._recall_open);
   CHECK(!!node.a()._saved_record);
   CHECK(node.a().may_sign_now());
}

// F3, the bound. Each change of the set starts the time again, and a
// change is a block: forks with different sets can alternate for as long
// as somebody signs them. All the holds together last no longer than
// recall_hold_limit; then the producer signs.
TEST_CASE("bft: the first signature is held for a bounded time in all", "[bft][record][recall]")
{
   TEST_START(logger);
   BftRestart node;
   std::filesystem::remove(node.record);
   node.waitFor(2s);
   node.answerTime = 6s;
   node.syncTime   = 4s;
   node.restart(true, false);
   REQUIRE(node.a()._recall_open);
   REQUIRE(node.a().recall_hold_limit() == 10s);
   auto one   = producerSet({"a", "b", "c", "d"});
   auto other = producerSet({"a", "b", "c", "e"});
   // Every two seconds the head is on a fork with the other set: each
   // time within the time for the answers, which would start again
   for (int i = 1; i <= 4; ++i)
   {
      node.pass(2s);
      node.a().set_producers({i % 2 ? other : one, nullptr});
      REQUIRE(node.a().is_producer());
      CHECK(node.a()._recall_spent == i * 2s);
      CHECK(node.a().record_held());
      CHECK(!node.a()._saved_record);
   }
   node.pass(1s);
   CHECK(node.a().record_held());
   // Ten seconds after it first asked, it signs
   node.pass(2s);
   CHECK(!node.a().record_held());
   CHECK(!node.a()._recall_open);
   CHECK(!!node.a()._saved_record);
   CHECK(node.a().may_sign_now());
   // and nothing holds it after that
   node.a().set_producers({other, nullptr});
   CHECK(!node.a().record_held());
   CHECK(node.a().may_sign_now());
}

// The bound covers the wait for a block that never comes as well: the
// time for the answers and the time for the block are one budget.
TEST_CASE("bft: the wait for a named block counts toward the same bound", "[bft][record][recall]")
{
   TEST_START(logger);
   BftRestart node;
   std::filesystem::remove(node.record);
   node.waitFor(1s);
   node.answerTime = 2s;
   node.syncTime   = 6s;
   node.restart(false);
   REQUIRE(node.a()._recall_open);
   auto foreign = makeBlock(node.headState(), "c", 1'000'002);
   node.send(makeViewChange("a", 1'000'000, foreign.info(), {"b", "c", "d"}));
   REQUIRE(node.a()._recall_pending.contains(foreign.id()));
   // 5 s held (the answers' time, and three seconds for the block), then
   // the set changes: the time for the answers starts again, and what is
   // left for all of it is 3 s, not 8
   node.pass(5s);
   REQUIRE(node.a().record_held());
   node.a().set_producers({producerSet({"a", "b", "c", "e"}), nullptr});
   CHECK(node.a()._recall_spent == 5s);
   node.pass(2s);
   CHECK(node.a().record_held());
   node.pass(2s);
   CHECK(!node.a().record_held());
   CHECK(!!node.a()._saved_record);
}

// F5. Taking something back must never cost the block that brought it. A
// view change of the producer's own that waits for a block is validated
// when the block arrives, inside the acceptance of the block; the
// validation runs a service to check signatures, and what that throws is
// not always a runtime_error.
TEST_CASE("bft: a view change that cannot be validated does not cost the block it names",
          "[bft][record][recall]")
{
   TEST_START(logger);
   BftRestart node;
   auto       block1 = makeBlock(node.headState(), "b", 5);
   auto       block2 = makeBlock(block1, "b", 5);
   node.enterView(5);
   node.send(block1);
   node.send(makePrepare(block1, "b"));
   node.send(makePrepare(block1, "c"));
   REQUIRE(node.committed(block1.id()));
   node.a().set_view(6);
   auto announced = ownViewChangeOf(node.a());
   REQUIRE(announced.data->best_prepared().unpack() == block1.id());

   std::filesystem::remove(node.record);
   node.waitFor(60s);
   node.restart(false);
   REQUIRE(node.a()._recall_open);
   REQUIRE(node.a().chain().get_state(block1.id()) == nullptr);
   node.send(announced);
   node.send(makeViewChange("a", 9, block2.info(), {"b", "c", "d"}));
   REQUIRE(node.a()._recall_pending.contains(block1.id()));
   REQUIRE(node.a()._recall_pending.contains(block2.id()));

   // An exception that is no runtime_error
   node.a()._recall_probe = [] { throw std::logic_error("the verify service failed"); };
   CHECK_NOTHROW(node.send(block1));
   node.ctx.restart();
   CHECK(node.a().chain().get_state(block1.id()) != nullptr);
   // The entry is gone, and nothing was taken from it
   CHECK(!node.a()._recall_pending.contains(block1.id()));
   CHECK(orderToXid(node.a().best_prepared).id() == Checksum256{});
   // and one that is no exception type at all
   node.a()._recall_probe = [] { throw 42; };
   CHECK_NOTHROW(node.send(block2));
   node.ctx.restart();
   CHECK(node.a().chain().get_state(block2.id()) != nullptr);
   CHECK(!node.a()._recall_pending.contains(block2.id()));
   CHECK(orderToXid(node.a().best_prepared).id() == Checksum256{});

   // The same when the view change arrives after the block: the message
   // is still noted as a view change of that producer
   CHECK_NOTHROW(node.send(makeViewChange("a", 11, block1.info(), {"b", "c", "d"})));
   node.ctx.restart();
   CHECK(orderToXid(node.a().best_prepared).id() == Checksum256{});
   {
      auto idx = node.a().active_producers[0]->getIndex(scriptProducer("a"));
      REQUIRE(idx);
      CHECK(node.a().producer_views[0][*idx].term == 11);
   }
   // Without the fault it is taken
   node.a()._recall_probe = nullptr;
   node.send(makeViewChange("a", 12, block1.info(), {"b", "c", "d"}));
   CHECK(orderToXid(node.a().best_prepared).id() == block1.id());
}

// The view changes that wait for their block are few (16), kept by the
// block they name, first come. A peer that holds that many of this
// producer's view changes from elsewhere can fill the places before the
// right one comes: then nothing is taken, which is where the node would be
// without any of this, and the time it can cost is the bounded one.
TEST_CASE("bft: the view changes kept for a block that is not here are few",
          "[bft][record][recall]")
{
   TEST_START(logger);
   BftRestart node;
   auto       block1 = makeBlock(node.headState(), "b", 5);
   node.enterView(5);
   node.send(block1);
   node.send(makePrepare(block1, "b"));
   node.send(makePrepare(block1, "c"));
   REQUIRE(node.committed(block1.id()));
   node.a().set_view(6);
   auto announced = ownViewChangeOf(node.a());
   REQUIRE(announced.data->best_prepared().unpack() == block1.id());

   std::filesystem::remove(node.record);
   node.waitFor(4s);
   node.answerTime = 1s;
   node.syncTime   = 5s;
   node.restart(false);
   REQUIRE(node.a()._recall_open);
   REQUIRE(node.a().chain().get_state(block1.id()) == nullptr);
   const auto limit = node_type::recall_pending_limit;
   REQUIRE(limit == 16);
   // A view change that names a block at or below the irreversible one
   // is not kept: that block will not arrive
   {
      auto num = node.a().chain().commit_index();
      auto old = makeViewChange("a", 3);
      // (an id of that height that is not the chain's block)
      for (int i = 0; i < 4; ++i)
         old.best_prepared[i] = static_cast<unsigned char>(num >> (24 - 8 * i));
      old.best_prepared[31] = 1;
      REQUIRE(getBlockNum(old.best_prepared) == num);
      REQUIRE(node.a().chain().get_state(old.best_prepared) == nullptr);
      node.send(old);
      CHECK(node.a()._recall_pending.empty());
   }
   std::vector<TestBlock> foreign;
   for (std::size_t i = 0; i < limit; ++i)
   {
      foreign.push_back(makeBlock(node.headState(), "c", 1'000'002 + 4 * i));
      node.send(makeViewChange("a", 1'000'000 + i, foreign.back().info(), {"b", "c", "d"}));
   }
   CHECK(node.a()._recall_pending.size() == limit);
   // The places are taken: the one that names a block of this chain is
   // not kept
   node.send(announced);
   CHECK(node.a()._recall_pending.size() == limit);
   CHECK(!node.a()._recall_pending.contains(block1.id()));
   // One that names a block that has a place replaces the one there
   node.send(makeViewChange("a", 2'000'000, foreign[3].info(), {"b", "c", "d"}));
   CHECK(node.a()._recall_pending.size() == limit);
   CHECK(node.a()._recall_pending.at(foreign[3].id()).data->term() == 2'000'000);
   // None of them moved the node
   CHECK(node.a().current_term < 1000);
   CHECK((node.a().best_prepared == node_type::BlockOrder{}));

   // The block arrives: nothing is taken (its view change had no place)
   node.send(block1);
   REQUIRE(node.a().chain().get_state(block1.id()) != nullptr);
   CHECK(orderToXid(node.a().best_prepared).id() == Checksum256{});
   CHECK(node.a()._recall_pending.size() == limit);
   CHECK(node.a()._recall_open);
   // The head is at the height of the blocks that were named: none of
   // them holds the first signature beyond the wait
   node.pass(5s);
   CHECK(!node.a().record_held());
   CHECK(!!node.a()._saved_record);
   CHECK(!node.a()._recall_open);
   // and the table is dropped once the producer has signed
   auto block2 = makeBlock(block1, "b", 5);
   node.send(block2);
   CHECK(node.a()._recall_pending.empty());
}

// A block that begins a change of the producers is prepared by a quorum
// of the producers it has and a quorum of those it will have
// (nextPrepares). A view change of the producer's own that names such a
// block is taken only with both.
TEST_CASE("bft: an own view change for a block of joint consensus needs both quorums",
          "[bft][record][recall]")
{
   TEST_START(logger);
   BftRestart node;
   auto       joint = makeBlock(node.headState(), "b", 5, setProducers(bft("a", "b", "c", "e")));
   node.enterView(5);
   node.send(joint);
   REQUIRE(node.a().chain().get_state(joint.id()) != nullptr);

   std::filesystem::remove(node.record);
   node.waitFor(60s);
   node.restart();
   REQUIRE(node.waiting());
   REQUIRE(node.a()._recall_open);
   auto* state = node.a().chain().get_state(joint.id());
   REQUIRE(state != nullptr);
   REQUIRE(!!state->nextProducers);
   auto before = promisesOf(node.a());
   using names = std::vector<std::string_view>;
   auto named  = [&](std::optional<names> nextPreparers)
   {
      auto result = makeViewChange("a", 7, joint.info(), {"b", "c", "d"});
      if (nextPreparers)
      {
         result.nextPrepares.emplace();
         for (auto name : *nextPreparers)
            result.nextPrepares->push_back({scriptProducer(name), {}});
      }
      return result;
   };
   // the quorum of the present producers only
   node.send(named(std::nullopt));
   CHECK(promisesOf(node.a()) == before);
   // two of the four producers to come
   node.send(named(names{"b", "c"}));
   CHECK(promisesOf(node.a()) == before);
   // three names, one of them not among the producers to come
   node.send(named(names{"b", "c", "d"}));
   CHECK(promisesOf(node.a()) == before);
   // both quorums
   node.send(named(names{"b", "c", "e"}));
   CHECK(orderToXid(node.a().best_prepared).id() == joint.id());
   CHECK(node.a().current_term == 5);
   CHECK(!node.a()._saved_record);
   // What it signs next names the block with both proofs, and so does
   // its first record
   {
      auto again = node.a().make_view_change();
      CHECK(again.best_prepared == joint.id());
      CHECK(again.prepares.size() >= 3);
      REQUIRE(!!again.nextPrepares);
      CHECK(again.nextPrepares->size() >= 3);
   }
   node.pass(61s);
   REQUIRE(!node.waiting());
   {
      auto store = peek(node.record);
      REQUIRE(store.find(scriptProducer("a")));
      CHECK(store.find(scriptProducer("a"))->bestPrepared.id == joint.id());
      CHECK(store.find(scriptProducer("a"))->prepares.size() >= 3);
      REQUIRE(!!store.find(scriptProducer("a"))->nextPrepares);
      CHECK(store.find(scriptProducer("a"))->nextPrepares->size() >= 3);
   }
}

// CFT has nothing to take back, and the case that shows it: the producer
// asked for votes in a term, was killed, and lost its record. The answers
// to that request arrive in its next life. They are votes for a candidate
// that this process never was: nobody is elected by them, and the node
// holds no vote in that term. (That it did vote in that term, for itself,
// it cannot learn from anything: the wait is what stands against a second
// vote.)
TEST_CASE("cft: the answers to a request of a lost life elect nobody", "[cft][record]")
{
   TEST_START(logger);
   RestartNode<CftConsensus> node({"a", "b", "c"});
   AccountNumber             a{"a"};
   AccountNumber             c{"c"};
   // Nobody answers, so the node asks for votes when its timer expires
   node.disconnect();
   runFor(node.ctx, 7s);
   auto asked = node.a().current_term;
   REQUIRE(node.a().voted_for == a);
   REQUIRE(node.a()._state == node_type::producer_state::candidate);
   {
      auto store = peek(node.record);
      REQUIRE(store.find(a));
      REQUIRE(store.find(a)->term == asked);
      REQUIRE(store.find(a)->votedFor == a);
   }

   std::filesystem::remove(node.record);
   node.waitFor(600s);
   node.restart();
   REQUIRE(node.waiting());
   REQUIRE(node.a().voted_for == AccountNumber{});
   auto answer = [&](std::string_view voter)
   {
      node.send(RequestVoteResponse{.term         = asked,
                                    .candidate_id = a,
                                    .voter_id     = AccountNumber{voter},
                                    .vote_granted = true,
                                    .signer       = Claim{}});
   };
   answer("b");
   answer("c");
   CHECK(node.a().current_term == asked);
   CHECK(node.a().voted_for == AccountNumber{});
   CHECK(node.a()._state == node_type::producer_state::follower);
   CHECK(node.a().votes_for_me[0].empty());
   CHECK(node.a().chain().getBlockContext() == nullptr);
   CHECK(!node.a()._saved_record);
   CHECK(!std::filesystem::exists(node.record));
   // While it waits no vote of its own leaves it, and nothing is written
   auto head = node.head();
   node.send(RequestVoteRequest{asked, c, head.header.blockNum, head.header.term, Claim{}});
   CHECK(node.a()._state == node_type::producer_state::follower);
   CHECK(!node.a()._saved_record);
   CHECK(!std::filesystem::exists(node.record));
   // After the wait the answers still elect nobody
   node.endWait();
   answer("b");
   answer("c");
   CHECK(node.a()._state != node_type::producer_state::leader);
   CHECK(node.a().chain().getBlockContext() == nullptr);
}

// ---------------------------------------------------------------------
// A leader that may not sign stands down
// ---------------------------------------------------------------------

// The store begins to fail while the node leads. The save before a block
// is finished finds nothing new to write and does not notice; the block is
// produced; what the block made the producer promise (its prepare) cannot
// be recorded, so it is not signed, and the leader stands down at once.
TEST_CASE("bft: a leader whose record cannot be written after a block stands down",
          "[bft][record]")
{
   TEST_START(logger);
   BftRestart node;
   node.enterView(4);
   REQUIRE(node.a()._state == node_type::producer_state::leader);
   node.pass(2s);
   REQUIRE(node.a()._state == node_type::producer_state::leader);
   auto head = node.head();
   REQUIRE(node.prepared(head.blockId));
   REQUIRE(node.a().may_sign_now());
   REQUIRE(node.a().state_checksum_signer() == scriptProducer("a"));
   // From here on every write fails (the directory of this file does not
   // exist)
   node.a()._consensus_record =
       std::make_unique<ConsensusRecordStore>(node.dir.path / "missing" / "consensus-record");
   for (int i = 0; i < 20 && node.head().blockId == head.blockId; ++i)
      node.pass(100ms);
   // Block B exists
   auto produced = node.head();
   REQUIRE(produced.header.blockNum == head.header.blockNum + 1);
   REQUIRE(produced.header.producer == scriptProducer("a"));
   // without a prepare of its producer
   CHECK(!node.prepared(produced.blockId));
   // and no further block is begun
   CHECK(node.a()._state == node_type::producer_state::follower);
   CHECK(node.a().chain().getBlockContext() == nullptr);
   CHECK(!node.a().may_sign_now());
   CHECK(node.a().state_checksum_signer() == AccountNumber{});
   node.pass(5s);
   CHECK(node.head().blockId == produced.blockId);
   CHECK(node.a()._state == node_type::producer_state::follower);
}

// A CFT leader that is given the name of another producer of the set
// stays the leader (the hand-over is the node's own). That name has no
// record: it waits, and the node produces nothing as it.
TEST_CASE("cft: a leader that may not sign stands down", "[cft][record]")
{
   TEST_START(logger);
   RestartNode<CftConsensus> node({"a", "b", "c"});
   for (int i = 0; i < 200 && node.a()._state != node_type::producer_state::candidate; ++i)
      node.pass(100ms);
   REQUIRE(node.a()._state == node_type::producer_state::candidate);
   node.send(RequestVoteResponse{.term         = node.a().current_term,
                                 .candidate_id = AccountNumber{"a"},
                                 .voter_id     = AccountNumber{"b"},
                                 .vote_granted = true,
                                 .signer       = Claim{}});
   REQUIRE(node.a()._state == node_type::producer_state::leader);
   REQUIRE(node.a().chain().getBlockContext() != nullptr);
   auto head = node.head();

   node.a().set_producer_id(AccountNumber{"b"});
   REQUIRE(node.waiting());
   REQUIRE(node.a()._state == node_type::producer_state::leader);
   // The block that is open is due within a second; the election timer
   // of a leader that nobody confirms takes three or more
   node.pass(1100ms);
   CHECK(node.a()._state == node_type::producer_state::follower);
   CHECK(node.a().chain().getBlockContext() == nullptr);
   CHECK(node.head().blockId == head.blockId);
   CHECK(!node.a().may_sign_now());
   CHECK(node.a().state_checksum_signer() == AccountNumber{});
   CHECK(peek(node.record).find(AccountNumber{"b"}) == nullptr);
}

// ---------------------------------------------------------------------
// A store that keeps failing; a booter whose record file is in the way
// ---------------------------------------------------------------------

// Every message that asks for a signature tries the store again. The
// failure is reported once, and then once a minute.
TEST_CASE("a record that cannot be written is reported once a minute", "[bft][record]")
{
   TEST_START(logger);
   TempDir dir{"psibase-consensus-record"};
   RestartNode<BftConsensus> node({"a", "b", "c", "d"},
                                  dir.path / "missing" / "consensus-record");
   // (the start has tried, and reported)
   REQUIRE(node.a()._record_failed);
   REQUIRE(node.a()._record_error_at);
   auto reported = *node.a()._record_error_at;
   auto held     = node.a()._record_errors_held;
   for (int i = 0; i < 5; ++i)
      REQUIRE(!node.a().save_consensus_record());
   CHECK(*node.a()._record_error_at == reported);
   CHECK(node.a()._record_errors_held == held + 5);
   // (the node's own timers try too, meanwhile: the next report is
   // theirs or this one's, and no sooner than a minute after the first)
   node.pass(61s);
   REQUIRE(!node.a().save_consensus_record());
   CHECK(*node.a()._record_error_at > reported);
   CHECK(*node.a()._record_error_at - reported >= 60s);
   reported = *node.a()._record_error_at;
   held     = node.a()._record_errors_held;
   for (int i = 0; i < 3; ++i)
      REQUIRE(!node.a().save_consensus_record());
   CHECK(*node.a()._record_error_at == reported);
   CHECK(node.a()._record_errors_held == held + 3);
   // When it works again that is said, and the next failure is reported
   // at once
   std::filesystem::create_directories(dir.path / "missing");
   REQUIRE(node.a().save_consensus_record());
   CHECK(!node.a()._record_failed);
   CHECK(!node.a()._record_error_at);
   CHECK(node.a().may_sign_now());
}

// push_boot can fail to make the record file the new chain's in one way:
// the directory holds a file of another chain and it cannot be renamed.
// Nothing is signed then; and when it can be renamed the node still knows
// that it booted the chain itself, and does not wait.
TEST_CASE("the node that boots a chain while its record file cannot be set aside",
          "[cft][record]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   TempDir                 dir{"psibase-consensus-record"};
   std::filesystem::create_directories(dir.path);
   auto file = dir.path / "consensus-record";
   {
      Checksum256 other;
      other.fill(0x5a);
      ConsensusRecordStore store{file};
      store.forChain(other);
      store.store(ConsensusRecord{.producer = AccountNumber{"a"}, .term = 99});
   }
   // (nothing can be renamed in the directory)
   REQUIRE(::chmod(dir.path.c_str(), 0500) == 0);
   auto restore = psibase::finally{[&] { ::chmod(dir.path.c_str(), 0700); }};
   NodeSet<node_type> nodes{ctx};
   nodes.nodes.push_back(std::make_unique<TestNode<node_type>>(
       ctx, AccountNumber{"a"}, std::make_shared<CompoundProver>(), TempDatabase{}, file));
   auto& a = nodes[0];
   boot<CftConsensus>(a, std::vector<std::string_view>{"a"});
   REQUIRE(a.chain().chainId() != Checksum256{});
   CHECK(!a._record_applied);
   CHECK(a._record_failed);
   CHECK(!a.may_sign_now());
   CHECK(a.current_term != 99);
   auto head = a.chain().get_head_state()->blockNum();
   runFor(ctx, 5s);
   // The sole producer of its own chain, and it produces nothing
   CHECK(a.chain().get_head_state()->blockNum() == head);
   CHECK(!a._saved_record);

   REQUIRE(::chmod(dir.path.c_str(), 0700) == 0);
   runFor(ctx, 10s);
   CHECK(a._record_applied);
   // no wait: it made the chain
   CHECK(!a._abstain_until);
   CHECK(!!a._saved_record);
   CHECK(a.chain().get_head_state()->blockNum() > head);
   CHECK(peek(file).chainId() == a.chain().chainId());
   CHECK(std::filesystem::exists(dir.path / "consensus-record.chain-5A5A5A5A5A5A5A5A"));
   a._record_timer.cancel();
}

// ---------------------------------------------------------------------
// The wait is visible
// ---------------------------------------------------------------------

// A producer that waits looks hung. Its operator is told when the wait
// starts (also on standard error, whatever the loggers are), about once a
// minute while it lasts, and when it ends; and no longer when the node
// does not wait any more.
TEST_CASE("the wait of a producer without a record is told to its operator", "[bft][record]")
{
   TEST_START(logger);
   RestartNode<BftConsensus> node({"a", "b", "c", "d"});
   std::filesystem::remove(node.record);
   std::vector<std::string> notices;
   std::vector<std::string> reminders;
   std::vector<bool>        status;
   node.configure = [&](node_type& n)
   {
      n._missing_record_wait_min = 200s;
      n._missing_record_wait_max = 200s;
      n._draw_record_wait        = [](auto min, auto) { return min; };
      n._record_notice           = [&](const std::string& text) { notices.push_back(text); };
      n._record_reminder         = [&](const std::string& text) { reminders.push_back(text); };
      n._on_record_waiting       = [&](bool waiting) { status.push_back(waiting); };
   };
   node.restart();
   REQUIRE(node.waiting());
   // Once, on standard error: the delay, the reason, and the option
   REQUIRE(notices.size() == 1);
   CHECK(notices[0].starts_with("No consensus record for a on this chain: what it signed before, "
                                "if anything, is not known. It signs nothing for another 200 s, "
                                "until about "));
   CHECK(notices[0].ends_with(
       "restart it with --skip-consensus-record-wait to end the wait. (The wait is drawn "
       "between 200 and 200 s: consensus-record-wait-min, consensus-record-wait-max)"));
   CHECK(status == std::vector<bool>{true});
   CHECK(node.a().record_waiting());

   // About once a minute, with the time that is left
   node.pass(59s);
   CHECK(reminders.empty());
   node.pass(2s);
   REQUIRE(reminders.size() == 1);
   CHECK(reminders[0].starts_with("Still waiting to start the consensus record of a: it signs "
                                  "nothing for another 1"));
   CHECK(reminders[0].find(" s. Restarting the node with --skip-consensus-record-wait ends the "
                           "wait") != std::string::npos);
   auto left = [](const std::string& text)
   {
      auto pos = text.find("for another ");
      return std::stoi(text.substr(pos + 12));
   };
   CHECK(left(reminders[0]) <= 140);
   CHECK(left(reminders[0]) >= 138);
   node.pass(120s);
   REQUIRE(reminders.size() == 3);
   CHECK(left(reminders[2]) <= 20);
   CHECK(left(reminders[2]) >= 16);
   CHECK(notices.size() == 1);
   CHECK(status == std::vector<bool>{true});

   // The wait ends: said once, and nothing after that
   node.pass(20s);
   REQUIRE(!node.waiting());
   CHECK(!node.a().record_waiting());
   CHECK(status == std::vector<bool>{true, false});
   node.pass(180s);
   CHECK(reminders.size() == 3);
   CHECK(notices.size() == 1);

   // A node that is given a name with a record while it waits is told no
   // more; nor one that is shutting down
   node.a().set_producer_id(AccountNumber{"c"});
   REQUIRE(node.waiting());
   CHECK(notices.size() == 2);
   CHECK(notices[1].starts_with("No consensus record for c on this chain"));
   CHECK(status == std::vector<bool>{true, false, true});
   node.pass(61s);
   CHECK(reminders.size() == 4);
   node.a().set_producer_id(AccountNumber{"a"});
   REQUIRE(!node.waiting());
   CHECK(status == std::vector<bool>{true, false, true, false});
   node.pass(180s);
   CHECK(reminders.size() == 4);
   node.a().set_producer_id(AccountNumber{"d"});
   REQUIRE(node.waiting());
   node.pass(61s);
   CHECK(reminders.size() == 5);
   node.a().async_shutdown();
   node.pass(180s);
   CHECK(reminders.size() == 5);
   CHECK(notices.size() == 3);
}

// The text on standard error is written by the node's thread. Standard
// error can be a pipe that nobody reads: the write must not wait for it.
TEST_CASE("the notice of the wait does not block on a full pipe", "[record]")
{
   int fds[2];
   REQUIRE(::pipe(fds) == 0);
   psibase::finally closeFds{[&]
                             {
                                ::close(fds[0]);
                                ::close(fds[1]);
                             }};
   // Fill the pipe (non-blocking for that only)
   auto flags = ::fcntl(fds[1], F_GETFL);
   REQUIRE(::fcntl(fds[1], F_SETFL, flags | O_NONBLOCK) == 0);
   std::vector<char> filler(65536, 'x');
   std::size_t       filled = 0;
   while (true)
   {
      auto n = ::write(fds[1], filler.data(), filler.size());
      if (n <= 0)
         break;
      filled += n;
   }
   // (to the last byte)
   while (::write(fds[1], filler.data(), 1) == 1)
      ++filled;
   REQUIRE(::fcntl(fds[1], F_SETFL, flags) == 0);
   REQUIRE((::fcntl(fds[1], F_GETFL) & O_NONBLOCK) == 0);

   // A blocking write would never return: nobody reads. (If it did block
   // the test would hang; the alarm turns that into a failure.)
   ::alarm(20);
   std::string text(700, 'n');
   node_type::write_record_notice(fds[1], text);
   ::alarm(0);
   // The descriptor is still a blocking one, and nothing was added
   CHECK((::fcntl(fds[1], F_GETFL) & O_NONBLOCK) == 0);
   REQUIRE(::fcntl(fds[0], F_SETFL, O_NONBLOCK) == 0);
   std::size_t drained = 0;
   while (true)
   {
      auto n = ::read(fds[0], filler.data(), filler.size());
      if (n <= 0)
         break;
      drained += n;
   }
   CHECK(drained == filled);

   // With room, the whole line arrives (it is longer than PIPE_BUF here)
   node_type::write_record_notice(fds[1], text);
   std::string got;
   while (true)
   {
      auto n = ::read(fds[0], filler.data(), filler.size());
      if (n <= 0)
         break;
      got.append(filler.data(), n);
   }
   CHECK(got == "psinode: " + text + "\n");

   // A descriptor that is closed is no error either
   int other[2];
   REQUIRE(::pipe(other) == 0);
   ::close(other[0]);
   auto ignored = ::signal(SIGPIPE, SIG_IGN);
   node_type::write_record_notice(other[1], text);
   ::signal(SIGPIPE, ignored);
   ::close(other[1]);
}

// ---------------------------------------------------------------------
// A node that is told to stop while it waits for one of these
// ---------------------------------------------------------------------

namespace
{
   // The producer's key, which the test takes away: from then on nothing
   // can be signed with it. (The claims of these chains name no service,
   // and for those an empty signature is one.)
   struct TakenAwayKey : psibase::Prover
   {
      std::vector<char> prove(std::span<const char>, const Claim&) const override
      {
         if (gone)
            throw std::runtime_error("the key is not here");
         return {};
      }
      bool remove(const Claim&) override { return false; }
      void get(std::vector<Claim>&) const override {}
      void get(std::vector<ClaimKey>&) const override {}
      bool gone = false;
   };

   // Whether the context has something left to wait for: what keeps
   // psinode's process alive after it was told to stop. The mock clock
   // stands, so a timer that waits goes on waiting.
   bool somethingWaits(boost::asio::io_context& ctx)
   {
      ctx.poll();
      bool result = !ctx.stopped();
      ctx.restart();
      return result;
   }
}  // namespace

// The timer that announces a producer's view again (bft.hpp
// sync_current_term) waits 30 seconds, where the producer is in a view it
// could not announce. Here its record cannot be written, so it may sign
// nothing. Told to stop, it does not wait for that timer, and nothing a
// stopping node still does sets it again.
TEST_CASE("bft: a producer that could not record its view is told to stop and waits for nothing",
          "[bft][record][leave]")
{
   TEST_START(logger);
   TempDir    dir{"psibase-consensus-record"};
   BftRestart node(dir.path / "missing" / "consensus-record");
   for (auto producer : {"b", "c", "d"})
      node.send(makeViewChange(producer, 4));
   REQUIRE(node.a().current_term == 4);
   REQUIRE(!node.waiting());
   // It is in the view and has not said so
   REQUIRE(node.a().is_view_outdated());
   REQUIRE(somethingWaits(node.ctx));

   node.nodes[1].async_shutdown();
   node.a().async_shutdown();
   CHECK(!somethingWaits(node.ctx));
   // What announces the view, in a node that is stopping (a message that
   // was on its way comes to this): the view is still not announced, and
   // no timer is set for it
   REQUIRE(node.a().is_view_outdated());
   node.a().sync_current_term();
   CHECK(!somethingWaits(node.ctx));
}

// The same timer where the record can be written and the view change
// cannot be signed: the key is gone.
TEST_CASE("bft: a producer that could not sign its view is told to stop and waits for nothing",
          "[bft][record][leave]")
{
   TEST_START(logger);
   auto       key = std::make_shared<TakenAwayKey>();
   BftRestart node({}, key);
   key->gone = true;
   for (auto producer : {"b", "c", "d"})
      node.send(makeViewChange(producer, 4));
   REQUIRE(node.a().current_term == 4);
   REQUIRE(!node.waiting());
   // The view is recorded (the record says what the producer may not
   // sign any more) and not announced
   REQUIRE(peek(node.record).find(scriptProducer("a")) != nullptr);
   REQUIRE(peek(node.record).find(scriptProducer("a"))->term == 4);
   REQUIRE(node.a().is_view_outdated());
   REQUIRE(somethingWaits(node.ctx));

   node.nodes[1].async_shutdown();
   node.a().async_shutdown();
   CHECK(!somethingWaits(node.ctx));
   REQUIRE(node.a().is_view_outdated());
   node.a().sync_current_term();
   CHECK(!somethingWaits(node.ctx));
}

// A producer that began without its record waits before it signs, and a
// timer looks once a second whether the wait is over (blocknet.hpp
// wait_for_record). Told to stop inside the wait, it does not wait for
// that second.
TEST_CASE("a producer that waits for its record is told to stop and waits for nothing",
          "[bft][record][leave]")
{
   TEST_START(logger);
   BftRestart node;
   std::filesystem::remove(node.record);
   node.waitFor(60s);
   node.restart();
   REQUIRE(node.waiting());
   node.pass(5s);
   REQUIRE(node.waiting());
   REQUIRE(somethingWaits(node.ctx));

   node.nodes[1].async_shutdown();
   node.a().async_shutdown();
   CHECK(!somethingWaits(node.ctx));
   // (the wait is not ended by the stop: the node signs nothing)
   CHECK(node.waiting());
   CHECK(!std::filesystem::exists(node.record));
}

TEST_CASE("consensus record: a full disk is an error, not a fault", "[.record-full-disk]")
{
   auto where = ::getenv("PSIBASE_TEST_FULL_DISK");
   REQUIRE(where != nullptr);
   auto                 file = std::filesystem::path(where) / "consensus-record";
   ConsensusRecordStore store{file};
   ConsensusRecord      alice{.producer = AccountNumber{"alice"}, .term = 3};
   std::string          message;
   try
   {
      // (twice: both slots are written to)
      store.store(alice);
      store.store(alice);
   }
   catch (std::exception& e)
   {
      message = e.what();
   }
   WARN("store: " << message);
   CHECK(message.find("No space left on device") != std::string::npos);
   CHECK(store.find(alice.producer) == nullptr);
   CHECK(!std::filesystem::exists(file));
   CHECK(!std::filesystem::exists(file.string() + ".tmp"));
}
