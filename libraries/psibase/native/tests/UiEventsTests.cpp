#include <psibase/UiEvents.hpp>

#include <psibase/BlockContext.hpp>
#include <psibase/EventIndexer.hpp>

#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>
#include <psio/pssz.hpp>

#include <algorithm>
#include <chrono>
#include <condition_variable>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <iterator>
#include <mutex>
#include <new>
#include <map>
#include <memory>
#include <random>

using namespace psibase;

namespace
{
   AccountNumber account(std::string_view name)
   {
      return AccountNumber{name};
   }

   std::vector<char> packed(AccountNumber              claimed,
                            std::uint64_t              type,
                            std::string_view           data,
                            bool                       isPublic,
                            std::vector<AccountNumber> audience = {})
   {
      UiEvent event;
      if (isPublic)
         event.audience = EventKey{};
      else
         event.audience = EventReaders{std::move(audience)};
      event.body = psio::nested<UiEventBody>::from(
          UiEventBody{claimed, type, std::vector<char>(data.begin(), data.end())});
      return psio::encode(psio::pssz{}, event);
   }

   // A subscription whose filters all read as `user` (none: anonymous)
   UiSubscription subscription(AccountNumber user, std::vector<UiEventFilter> filters)
   {
      for (auto& filter : filters)
         filter.user = user;
      return UiSubscription{std::move(filters)};
   }

   struct Received
   {
      BlockNum                 block;
      std::vector<UiEventBody> events;
      std::uint32_t            sub = 0;
      // The block's time, as the delivery said it
      std::uint32_t time = 0;
   };

   struct TestSink : UiEventSink
   {
      std::vector<BlockNum>                  subscribed;
      std::vector<Received>                  received;
      std::vector<std::pair<BlockNum, bool>> resets;
      // How many runs each delivery came as
      std::vector<std::size_t> runCounts;
      bool                     accept = true;

      void uiSubscribed(BlockNum after) override { subscribed.push_back(after); }
      std::vector<std::pair<std::uint32_t, BlockNum>> gaps;
      void uiGap(std::uint32_t sub, BlockNum oldest) override { gaps.push_back({sub, oldest}); }
      // What a connection does when it comes to send: copies each run out
      // of stream memory, and has the bodies and their sizes
      bool uiEvents(const UiStreamEvents& events) override
      {
         if (!accept)
            return false;
         std::vector<char>          scratch, bodies;
         std::vector<std::uint32_t> sizes;
         for (const auto& run : events.runs)
            REQUIRE(copyRun(*events.stream, run, events.expires, scratch, sizes, bodies));
         Received    r{events.block, {}, events.sub, events.time};
         std::size_t at = 0;
         for (auto size : sizes)
         {
            std::span<const char> body{bodies.data() + at, size};
            REQUIRE(psio::validate_strict<UiEventBody>(psio::pssz{}, body).ok());
            r.events.push_back(psio::decode<UiEventBody>(psio::pssz{}, body));
            at += size;
         }
         REQUIRE(!r.events.empty());
         received.push_back(std::move(r));
         runCounts.push_back(events.runs.size());
         return true;
      }
      void uiReset(BlockNum after, bool unsubscribed) override
      {
         resets.push_back({after, unsubscribed});
      }
   };

   Checksum256 idOf(int i);

   std::string text(const UiEventBody& body)
   {
      return std::string(body.data.begin(), body.data.end());
   }

   // The events of a block, for a test of the dispatcher by itself
   struct TestBlock
   {
      BlockNum      blockNum = 0;
      std::uint32_t time     = 0;
      Checksum256   blockId  = {};
      Checksum256   previous = {};
      struct Event
      {
         AccountNumber     caller;
         EventKind         kind;
         std::vector<char> bytes;
      };
      std::vector<Event> events;
      void append(AccountNumber caller, EventKind kind, std::span<const char> event)
      {
         events.push_back({caller, kind, {event.begin(), event.end()}});
      }
      std::uint32_t count() const { return static_cast<std::uint32_t>(events.size()); }
   };

   std::shared_ptr<TestBlock> makeBlock(BlockNum num, std::uint32_t = 0)
   {
      auto block      = std::make_shared<TestBlock>();
      block->blockNum = num;
      return block;
   }

   // What the chain thread and the dispatch thread do with a block, in
   // one: the events are written into the dispatcher's ring and delivered
   // from there. Returns the first part (all of it, unless the ring's end
   // fell between two events).
   StreamedBlock dispatch(UiEventDispatcher& dispatcher, const TestBlock& block)
   {
      std::vector<StreamedBlock> parts;
      auto&                      ring = dispatcher.stream();
      for (const auto& e : block.events)
      {
         const auto pos = ring.event(e.caller, e.kind, e.bytes);
         if (parts.empty() || parts.back().pos + parts.back().offsets.back() != pos ||
             pos % ring.capacity() == 0)
            parts.push_back(StreamedBlock{.blockNum = block.blockNum,
                                          .time     = block.time,
                                          .blockId  = block.blockId,
                                          .previous = block.previous,
                                          .pos      = pos,
                                          .expires  = eventClockMs() + dispatcher.lifetimeMs,
                                          .offsets  = {0}});
         parts.back().offsets.push_back(static_cast<std::uint32_t>(ring.tail() - parts.back().pos));
      }
      if (parts.empty())
         parts.push_back(StreamedBlock{.blockNum = block.blockNum,
                                       .time     = block.time,
                                       .blockId  = block.blockId,
                                       .previous = block.previous,
                                       .expires  = eventClockMs() + dispatcher.lifetimeMs,
                                       .offsets  = {0}});
      for (auto& part : parts)
         dispatcher.deliver(part);
      return std::move(parts.front());
   }
}  // namespace

TEST_CASE("dispatch: the caller is the service, whatever the event claims", "[uievents]")
{
   UiEventDispatcher dispatcher;
   auto              sink = std::make_shared<TestSink>();
   dispatcher.subscribe(sink, subscription({}, {{account("tokens"), ~0ull}}));

   auto block = makeBlock(7);
   block->append(account("tokens"), EventKind::ui, packed(account("liar"), 1, "hello", true));
   dispatch(dispatcher, *block);

   REQUIRE(sink->received.size() == 1);
   REQUIRE(sink->received[0].events.size() == 1);
   CHECK(sink->received[0].block == 7);
   CHECK(sink->received[0].events[0].service == account("tokens"));
   CHECK(sink->received[0].events[0].type == (1 | eventKindBit(EventKind::ui)));
   CHECK(text(sink->received[0].events[0]) == "hello");
}

TEST_CASE("dispatch: who may see an event", "[uievents]")
{
   UiEventDispatcher dispatcher;
   auto              anon  = std::make_shared<TestSink>();
   auto              alice = std::make_shared<TestSink>();
   auto              bob   = std::make_shared<TestSink>();
   auto              other = std::make_shared<TestSink>();
   dispatcher.subscribe(anon, subscription({}, {{account("tokens"), ~0ull}}));
   dispatcher.subscribe(alice, subscription(account("alice"), {{account("tokens"), ~0ull}}));
   dispatcher.subscribe(bob, subscription(account("bob"), {{account("tokens"), ~0ull}}));
   // Another service's subscriber sees none of this
   dispatcher.subscribe(other, subscription(account("alice"), {{account("symbol"), ~0ull}}));

   auto block = makeBlock(1);
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "public", true));
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "nobody", false));
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "alice", false, {account("alice")}));
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "both", false, {account("alice"), account("bob")}));
   // In the audience twice: sent once
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "twice", false, {account("bob"), account("bob")}));
   // Naming the empty account does not make an event public
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "empty", false, {AccountNumber{}}));
   // A public event with an audience is public
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "public2", true, {account("bob")}));
   dispatch(dispatcher, *block);

   auto names = [](const TestSink& sink)
   {
      std::vector<std::string> result;
      for (const auto& r : sink.received)
         for (const auto& e : r.events)
            result.push_back(text(e));
      return result;
   };
   CHECK(names(*anon) == std::vector<std::string>{"public", "public2"});
   CHECK(names(*alice) == std::vector<std::string>{"public", "alice", "both", "public2"});
   CHECK(names(*bob) == std::vector<std::string>{"public", "both", "twice", "public2"});
   CHECK(names(*other).empty());
}

TEST_CASE("dispatch: type masks", "[uievents]")
{
   UiEventDispatcher dispatcher;
   auto              trades = std::make_shared<TestSink>();
   auto              all    = std::make_shared<TestSink>();
   dispatcher.subscribe(trades, subscription({}, {{account("exchange"), eventKindBits | 0b010}}));
   // A service named twice: the masks are joined
   dispatcher.subscribe(all,
                        subscription({}, {{account("exchange"), eventKindBits | 0b001},
                                            {account("exchange"), eventKindBits | 0b110}}));

   auto block = makeBlock(1);
   block->append(account("exchange"), EventKind::ui, packed({}, 0b001, "a", true));
   block->append(account("exchange"), EventKind::ui, packed({}, 0b010, "b", true));
   block->append(account("exchange"), EventKind::ui, packed({}, 0b100, "c", true));
   // Not one bit: sent to nobody
   block->append(account("exchange"), EventKind::ui, packed({}, 0b011, "two bits", true));
   block->append(account("exchange"), EventKind::ui, packed({}, 0, "no bit", true));
   dispatch(dispatcher, *block);

   REQUIRE(trades->received.size() == 1);
   REQUIRE(trades->received[0].events.size() == 1);
   CHECK(text(trades->received[0].events[0]) == "b");
   REQUIRE(all->received.size() == 1);
   CHECK(all->received[0].events.size() == 3);
}

TEST_CASE("dispatch: malformed events are sent to nobody", "[uievents]")
{
   UiEventDispatcher dispatcher;
   auto              sink = std::make_shared<TestSink>();
   dispatcher.subscribe(sink, subscription({}, {{account("tokens"), ~0ull}}));

   auto block = makeBlock(1);
   auto good  = packed({}, 1, "good", true);
   block->append(account("tokens"), EventKind::ui, std::vector<char>{});
   block->append(account("tokens"), EventKind::ui, std::vector<char>{1, 2, 3});
   block->append(account("tokens"), EventKind::ui, std::span{good}.first(good.size() - 3));
   block->append(account("tokens"), EventKind::ui, std::vector<char>(100, char(0xff)));
   block->append(account("tokens"), EventKind::ui, good);
   std::mt19937 rng{12345};
   for (int i = 0; i < 200; ++i)
   {
      auto bytes = good;
      bytes[rng() % bytes.size()] ^= static_cast<char>(1 + rng() % 255);
      block->append(account("tokens"), EventKind::ui, bytes);
   }
   dispatch(dispatcher, *block);
   // Whatever survived a flipped byte is still a well-formed body from
   // `tokens`: uiEvents checks each one.
   REQUIRE(sink->received.size() == 1);
   CHECK(sink->received[0].events.size() >= 1);
   for (const auto& e : sink->received[0].events)
      CHECK(e.service == account("tokens"));
}

// Nothing about a block is 16 bits wide: more than 65536 events in one
// block are delivered like any others, live and replayed.
TEST_CASE("dispatch: a block of 65535, 65536 and 65537 events", "[uievents][wide]")
{
   for (std::uint32_t n : {65535u, 65536u, 65537u})
   {
      INFO("events in the block: " << n);
      UiEventDispatcher dispatcher;
      auto              few  = std::make_shared<TestSink>();
      auto              many = std::make_shared<TestSink>();
      dispatcher.subscribe(few, subscription(account("few"), {{account("tokens"), ~0ull}}));
      dispatcher.subscribe(many, subscription(account("many"), {{account("tokens"), ~0ull}}));

      auto block = makeBlock(1, n);
      std::map<std::string, std::vector<std::uint32_t>> expected;
      for (std::uint32_t i = 0; i < n; ++i)
      {
         std::vector<AccountNumber> audience;
         // The first, the last two, and the ones either side of 2^16
         if (i == 0 || i == 300 || i + 2 >= n || i == 65534)
         {
            audience.push_back(account("few"));
            expected["few"].push_back(i);
         }
         if (i % 2 == 1 || i + 1 == n)
         {
            audience.push_back(account("many"));
            expected["many"].push_back(i);
         }
         block->append(account("tokens"), EventKind::ui,
                       packed({}, 1, std::to_string(i), false, audience));
      }
      REQUIRE(block->count() == n);
      auto streamed = dispatch(dispatcher, *block);

      auto check = [&](const TestSink& sink, const std::string& name)
      {
         REQUIRE(sink.received.size() == 1);
         std::vector<std::uint32_t> got;
         for (const auto& e : sink.received[0].events)
            got.push_back(static_cast<std::uint32_t>(std::stoul(text(e))));
         CHECK(got == expected[name]);
      };
      check(*few, "few");
      check(*many, "many");

      // A subscription that starts late is given the same block out of
      // stream memory
      auto late     = std::make_shared<TestSink>();
      auto lateMany = std::make_shared<TestSink>();
      auto added = dispatcher.subscribe(late, subscription(account("few"), {{account("tokens"), ~0ull}}));
      REQUIRE(added.size() == 1);
      REQUIRE(dispatcher.replay(added[0], streamed));
      check(*late, "few");
      added = dispatcher.subscribe(lateMany,
                                   subscription(account("many"), {{account("tokens"), ~0ull}}));
      REQUIRE(added.size() == 1);
      REQUIRE(dispatcher.replay(added[0], streamed));
      check(*lateMany, "many");
   }
}

// A connection is given runs: events that lie one after another in stream
// memory and are all its own are one entry of its queue; the ones in
// between, which are somebody else's or nobody's, are never part of a run.
TEST_CASE("dispatch: a connection's events as runs", "[uievents]")
{
   UiEventDispatcher dispatcher;
   auto              alice = std::make_shared<TestSink>();
   auto              bob   = std::make_shared<TestSink>();
   auto              all   = std::make_shared<TestSink>();
   dispatcher.subscribe(alice, subscription(account("alice"), {{account("tokens"), ~0ull}}));
   dispatcher.subscribe(bob, subscription(account("bob"), {{account("tokens"), ~0ull}}));
   dispatcher.subscribe(all, subscription({}, {{account("tokens"), ~0ull}}));

   auto block = makeBlock(1);
   auto to    = [&](std::string_view text, std::vector<AccountNumber> audience)
   { block->append(account("tokens"), EventKind::ui, packed({}, 1, text, false, audience)); };
   // alice: a0 a1 | a2 | a3 a4   (three runs)      bob: b0 | b1 (two)
   to("a0", {account("alice")});
   to("a1", {account("alice")});
   to("b0", {account("bob")});
   to("a2", {account("alice")});
   // Not an event: it is sent to nobody and is in nobody's run
   block->append(account("tokens"), EventKind::ui, std::vector<char>{1, 2, 3});
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "p0", true));
   to("a3", {account("alice"), account("bob")});
   to("a4", {account("alice")});
   auto streamed = dispatch(dispatcher, *block);

   auto texts = [](const TestSink& sink)
   {
      std::vector<std::string> result;
      for (const auto& e : sink.received.at(0).events)
         result.push_back(text(e));
      return result;
   };
   CHECK(texts(*alice) == std::vector<std::string>{"a0", "a1", "a2", "p0", "a3", "a4"});
   // a0 a1 | (b0) | a2 | (not an event) | p0 a3 a4
   CHECK(alice->runCounts == std::vector<std::size_t>{3});
   CHECK(texts(*bob) == std::vector<std::string>{"b0", "p0", "a3"});
   // b0 | (a2) | p0 a3
   CHECK(bob->runCounts == std::vector<std::size_t>{2});
   CHECK(texts(*all) == std::vector<std::string>{"p0"});
   CHECK(all->runCounts == std::vector<std::size_t>{1});
   // Eight records are in stream memory, one after another; seven are events
   CHECK(streamed.offsets.size() == 9);
   CHECK(std::count(streamed.valid.begin(), streamed.valid.end(), true) == 7);

   // What is in the ring is what is sent: the block can go without it
   // mattering to anybody
   block.reset();
   auto late  = std::make_shared<TestSink>();
   auto added = dispatcher.subscribe(late, subscription(account("bob"), {{account("tokens"), ~0ull}}));
   REQUIRE(dispatcher.replay(added.at(0), streamed));
   CHECK(texts(*late) == std::vector<std::string>{"b0", "p0", "a3"});
}

// Stream memory is good until a time, and is written over when it is
// full: a connection that comes to copy after either is too slow, and
// knows it.
TEST_CASE("stream memory: expired or written over is not copied", "[uievents]")
{
   struct Keep : UiEventSink
   {
      std::vector<UiStreamRun> runs;
      std::uint64_t            expires = 0;
      const EventStream*       stream  = nullptr;
      void                     uiSubscribed(BlockNum) override {}
      void                     uiGap(std::uint32_t, BlockNum) override {}
      void                     uiReset(BlockNum, bool) override {}
      bool                     uiEvents(const UiStreamEvents& events) override
      {
         runs.assign(events.runs.begin(), events.runs.end());
         expires = events.expires;
         stream  = events.stream;
         return true;
      }
      bool copy()
      {
         std::vector<char>          scratch, bodies;
         std::vector<std::uint32_t> sizes;
         for (const auto& run : runs)
            if (!copyRun(*stream, run, expires, scratch, sizes, bodies))
               return false;
         return !sizes.empty();
      }
   };
   // A small stream: 64 KiB
   UiEventDispatcher dispatcher{std::size_t{64} << 10};
   auto              sink = std::make_shared<Keep>();
   dispatcher.subscribe(sink, subscription({}, {{account("tokens"), ~0ull}}));
   auto send = [&](BlockNum num, std::size_t count)
   {
      auto block = makeBlock(num);
      for (std::size_t i = 0; i < count; ++i)
         block->append(account("tokens"), EventKind::ui,
                       packed({}, 1, std::string(1000, 'x'), true));
      return dispatch(dispatcher, *block);
   };
   auto first = send(1, 4);
   CHECK(sink->copy());
   // Still there after a little more
   auto firstRuns = sink->runs;
   auto firstExp  = sink->expires;
   send(2, 4);
   sink->runs    = firstRuns;
   sink->expires = firstExp;
   CHECK(sink->copy());
   // Written over once the stream has gone round
   for (BlockNum num = 3; num < 20; ++num)
      send(num, 8);
   sink->runs    = firstRuns;
   sink->expires = firstExp;
   CHECK(!sink->copy());
   CHECK(!dispatcher.stream().intact(first.pos));
   // And a block that is no longer there is not replayed
   auto late  = std::make_shared<TestSink>();
   auto added = dispatcher.subscribe(late, subscription({}, {{account("tokens"), ~0ull}}));
   CHECK(!dispatcher.replay(added.at(0), first));
   CHECK(late->received.empty());
   dispatcher.unsubscribe(late.get());

   // Expired: nothing has to be written over for that
   dispatcher.lifetimeMs = 0;
   send(20, 1);
   CHECK(!sink->copy());
   dispatcher.lifetimeMs = 60000;
   send(21, 1);
   CHECK(sink->copy());
}

TEST_CASE("dispatch: unsubscribe, replace, dead sinks, slow sinks", "[uievents]")
{
   UiEventDispatcher dispatcher;
   auto              a = std::make_shared<TestSink>();
   auto              b = std::make_shared<TestSink>();
   auto              c = std::make_shared<TestSink>();
   auto              d = std::make_shared<TestSink>();
   dispatcher.subscribe(a, subscription({}, {{account("tokens"), ~0ull}}));
   dispatcher.subscribe(b, subscription({}, {{account("tokens"), ~0ull}}));
   dispatcher.subscribe(c, subscription({}, {{account("tokens"), ~0ull}}));
   dispatcher.subscribe(d, subscription({}, {{account("tokens"), ~0ull}}));
   CHECK(dispatcher.subscribers() == 4);

   auto send = [&](BlockNum num)
   {
      auto block = makeBlock(num);
      block->append(account("tokens"), EventKind::ui, packed({}, 1, "x", true));
      dispatch(dispatcher, *block);
   };
   send(1);
   CHECK(a->received.size() == 1);

   dispatcher.unsubscribe(a.get());
   // Replaced by a subscription to something else
   dispatcher.subscribe(b, subscription({}, {{account("symbol"), ~0ull}}));
   // Gone without unsubscribing
   auto* raw = c.get();
   c.reset();
   (void)raw;
   // Cannot keep up
   d->accept = false;
   send(2);
   CHECK(a->received.size() == 1);
   CHECK(b->received.size() == 1);
   CHECK(d->received.size() == 1);
   CHECK(d->resets == std::vector<std::pair<BlockNum, bool>>{{2, true}});
   CHECK(dispatcher.subscribers() == 1);

   // No filters: unsubscribes
   dispatcher.subscribe(b, UiSubscription{});
   CHECK(dispatcher.subscribers() == 0);
   send(3);
   CHECK(b->received.size() == 1);
}

TEST_CASE("hub: disabled keeps nothing; publish, fork, subscribe", "[uievents]")
{
   auto hub = std::make_shared<UiEventHub>();
   CHECK(!hub->enabled());
   CHECK(hub->open() == nullptr);

   // The dispatch thread of this test: run when asked
   auto run = [&] { hub->pump(); };
   hub->start(UiEventHub::Mode::manual);
   REQUIRE(hub->enabled());

   Checksum256 ids[6] = {};
   for (int i = 0; i < 6; ++i)
      ids[i][0] = static_cast<std::uint8_t>(i + 1);
   auto publish = [&](BlockNum num, const Checksum256& id, const Checksum256& previous,
                      std::string_view text)
   {
      auto block = hub->open();
      REQUIRE(block);
      CHECK(block->count() == 0);
      block->blockNum = num;
      block->blockId  = id;
      block->previous = previous;
      if (!text.empty())
         block->append(account("tokens"), EventKind::ui, packed({}, 1, text, true));
      hub->publish(std::move(block));
   };

   publish(10, ids[0], {}, "before");
   run();
   auto sink = std::make_shared<TestSink>();
   hub->subscribe(sink, subscription({}, {{account("tokens"), ~0ull}}));
   run();
   CHECK(sink->subscribed == std::vector<BlockNum>{10});
   CHECK(sink->received.empty());

   publish(11, ids[1], ids[0], "a");
   publish(12, ids[2], ids[1], "");
   publish(13, ids[3], ids[2], "b");
   run();
   REQUIRE(sink->received.size() == 2);
   CHECK(sink->received[0].block == 11);
   CHECK(sink->received[1].block == 13);
   CHECK(sink->resets.empty());

   // A block that does not follow the last one: a fork
   publish(13, ids[4], ids[2], "b'");
   run();
   CHECK(sink->resets == std::vector<std::pair<BlockNum, bool>>{{12, false}});
   REQUIRE(sink->received.size() == 3);
   CHECK(text(sink->received[2].events[0]) == "b'");

   // The head is what was just published: nothing to say
   hub->headChanged(13, ids[4]);
   run();
   CHECK(sink->resets.size() == 1);
   // The head moved to a block whose events were not seen
   hub->headChanged(12, ids[2]);
   run();
   CHECK(sink->resets.back() == std::pair<BlockNum, bool>{12, false});
   publish(13, ids[5], ids[2], "c");
   run();
   CHECK(sink->resets.size() == 2);
   CHECK(sink->received.size() == 4);

   hub->unsubscribe(sink.get());
   run();
   publish(14, ids[0], ids[5], "d");
   run();
   CHECK(sink->received.size() == 4);

   hub->stop();
   CHECK(hub->open() == nullptr);
   const auto tail = hub->ring().tail();
   hub->headChanged(1, ids[0]);
   CHECK(hub->ring().tail() == tail);
}

// What a client parses (programs/psinode/tests/test_ui_events.py does):
// a packed UiEventBody is a 2-byte header (the size of what follows before
// the data), the service, the type, the 2-byte position of the data from
// the end of the header, and the data. Two bytes because the data is
// bounded (maxUiEventData).
TEST_CASE("the bytes of a UiEventBody", "[uievents]")
{
   static_assert(psio::auto_pssz_width_v<UiEventBody> == 2);
   static_assert(psio::auto_pssz_width_v<UiEvent> == 2);
   std::string_view text  = "hello";
   auto             bytes = psio::encode(
       psio::pssz{}, UiEventBody{account("tokens"), 4, std::vector<char>(text.begin(), text.end())});
   REQUIRE(bytes.size() == 2 + 8 + 8 + 2 + text.size());
   std::uint64_t service, type;
   std::uint16_t header, offset;
   std::memcpy(&header, bytes.data(), 2);
   std::memcpy(&service, bytes.data() + 2, 8);
   std::memcpy(&type, bytes.data() + 10, 8);
   std::memcpy(&offset, bytes.data() + 18, 2);
   CHECK(header == 18);
   CHECK(service == account("tokens").value);
   CHECK(type == 4);
   CHECK(offset == 18);
   CHECK(std::string_view{bytes.data() + 2 + offset, bytes.size() - 2 - offset} == text);

   // The whole event: two 2-byte offsets, the audience (which form, one
   // offset, the accounts), the body
   auto event = packed({}, 4, text, false, {account("alice"), account("bob")});
   CHECK(event.size() == 2 + 2 + 2 + 1 + 2 + 2 + 2 * 8 + bytes.size());
   // To a key: the 32 bytes of the key in place of the list
   CHECK(packed({}, 4, text, true).size() == 2 + 2 + 2 + 1 + 32 + bytes.size());
   // The largest there is
   auto largest = psio::encode(
       psio::pssz{},
       UiEvent{EventReaders{std::vector<AccountNumber>(maxUiEventAudience, account("alice"))},
               psio::nested<UiEventBody>::from(
                   UiEventBody{account("tokens"), 1, std::vector<char>(maxUiEventData)})});
   CHECK(largest.size() == maxUiEventSize);
}

TEST_CASE("dispatch: an event over the bounds is sent to nobody", "[uievents]")
{
   UiEventDispatcher dispatcher;
   auto              sink = std::make_shared<TestSink>();
   dispatcher.subscribe(sink, subscription(account("alice"), {{account("tokens"), ~0ull}}));

   // Built by hand: the encoder refuses to write these
   auto raw = [](std::size_t accounts, std::size_t dataSize)
   {
      // [u16 18][service][type][u16 where the data is][data]
      std::vector<char> body(20 + dataSize, 'd');
      std::uint64_t     type   = 1;
      std::uint16_t     fixed  = 18;
      std::memcpy(body.data(), &fixed, 2);
      std::memset(body.data() + 2, 0, 8);
      std::memcpy(body.data() + 10, &type, 8);
      std::memcpy(body.data() + 18, &fixed, 2);
      // [u16 4][u16 audience at][u16 body at][u8 readers][u16 2][u16 accounts at][accounts]
      std::vector<char> event(11 + accounts * 8);
      std::uint16_t     four       = 4;
      std::uint16_t     two        = 2;
      std::uint16_t     bodyAt     = static_cast<std::uint16_t>(event.size() - 2);
      std::memcpy(event.data(), &four, 2);
      std::memcpy(event.data() + 2, &four, 2);
      std::memcpy(event.data() + 4, &bodyAt, 2);
      event[6] = 0;
      std::memcpy(event.data() + 7, &two, 2);
      std::memcpy(event.data() + 9, &two, 2);
      for (std::size_t i = 0; i < accounts; ++i)
      {
         auto value = AccountNumber{"alice"}.value;
         std::memcpy(event.data() + 11 + i * 8, &value, 8);
      }
      event.insert(event.end(), body.begin(), body.end());
      return event;
   };
   // The hand-built form is what the encoder writes
   {
      auto same = packed({}, 1, std::string(10, 'd'), false, {account("alice"), account("alice")});
      REQUIRE(raw(2, 10) == same);
   }
   auto block = makeBlock(1);
   block->append(account("tokens"), EventKind::ui, raw(2, 10));
   block->append(account("tokens"), EventKind::ui, raw(maxUiEventAudience, maxUiEventData));  // at the bounds
   block->append(account("tokens"), EventKind::ui, raw(maxUiEventAudience + 1, 10));
   block->append(account("tokens"), EventKind::ui, raw(1, maxUiEventData + 1));
   dispatch(dispatcher, *block);
   REQUIRE(sink->received.size() == 1);
   REQUIRE(sink->received[0].events.size() == 2);
   CHECK(sink->received[0].events[0].data.size() == 10);
   CHECK(sink->received[0].events[1].data.size() == maxUiEventData);
}

TEST_CASE("kinds: one stream in the order emitted, the node says which kind", "[uievents]")
{
   UiEventDispatcher dispatcher;
   auto              all     = std::make_shared<TestSink>();
   auto              history = std::make_shared<TestSink>();
   auto              ui      = std::make_shared<TestSink>();
   auto              one     = std::make_shared<TestSink>();
   dispatcher.subscribe(all, subscription({}, {{account("tokens"), ~0ull}}));
   dispatcher.subscribe(
       history, subscription({}, {{account("tokens"), eventKindBit(EventKind::history) | eventTypeBits}}));
   dispatcher.subscribe(
       ui, subscription({}, {{account("tokens"), eventKindBit(EventKind::ui) | eventTypeBits}}));
   // History events of one type only
   dispatcher.subscribe(
       one, subscription({}, {{account("tokens"), eventKindBit(EventKind::history) | 0b10}}));

   auto block = makeBlock(1);
   block->append(account("tokens"), EventKind::ui, packed({}, 0b01, "u1", true));
   block->append(account("tokens"), EventKind::history, packed({}, 0b01, "h1", true));
   // The kind is the one it was emitted as, whatever the service put in the kind bits
   block->append(account("tokens"), EventKind::history,
                 packed({}, 0b10 | eventKindBit(EventKind::ui), "h2", true));
   block->append(account("tokens"), EventKind::ui, packed({}, 0b10, "u2", true));
   // Not a kind
   block->append(account("tokens"), static_cast<EventKind>(7), packed({}, 0b01, "x", true));
   dispatch(dispatcher, *block);

   auto names = [](const TestSink& sink)
   {
      std::vector<std::string> result;
      for (const auto& r : sink.received)
         for (const auto& e : r.events)
            result.push_back(text(e));
      return result;
   };
   CHECK(names(*all) == std::vector<std::string>{"u1", "h1", "h2", "u2"});
   CHECK(names(*history) == std::vector<std::string>{"h1", "h2"});
   CHECK(names(*ui) == std::vector<std::string>{"u1", "u2"});
   CHECK(names(*one) == std::vector<std::string>{"h2"});
   REQUIRE(all->received.size() == 1);
   CHECK(all->received[0].events[0].type == (0b01 | eventKindBit(EventKind::ui)));
   CHECK(all->received[0].events[1].type == (0b01 | eventKindBit(EventKind::history)));
   CHECK(all->received[0].events[2].type == (0b10 | eventKindBit(EventKind::history)));

}

// The notify mark (gofractally/psibase#2853). The same events, with the same
// types expected, are in the Rust node's test of the same name
// (rust/node/psinode-native/src/ui_events.rs): the two nodes are held to
// one answer.
TEST_CASE("the notify mark is kept only on a UI event with named readers", "[uievents]")
{
   const auto ui      = eventKindBit(EventKind::ui);
   const auto history = eventKindBit(EventKind::history);
   auto       soon    = [](std::uint64_t step) { return step << eventSoonShift; };
   auto       toAlice = [](std::uint64_t bits)
   { return packed({}, bits, "x", false, {account("alice")}); };
   // An event for a group: a key that is not zero
   auto toGroup = [](std::uint64_t bits)
   {
      UiEvent  event;
      EventKey key;
      key.key[5]     = 1;
      event.audience = key;
      event.body     = psio::nested<UiEventBody>::from(UiEventBody{{}, bits, {'x'}});
      return psio::encode(psio::pssz{}, event);
   };
   // The type of an event as the node vouches for it (checkedRecord: what
   // a test chain is given), whoever is sent it
   auto typeOf = [](EventKind kind, const std::vector<char>& event)
   {
      UiEventDispatcher dispatcher;
      auto              block = makeBlock(1);
      block->append(account("tokens"), kind, event);
      auto              part = dispatch(dispatcher, *block);
      AccountNumber     caller;
      EventKind         was = EventKind::ui;
      std::vector<char> out;
      REQUIRE(checkedRecord(dispatcher.stream(), part, 0, caller, was, out));
      CHECK(caller == account("tokens"));
      CHECK(was == kind);
      return psio::from_pssz<UiEvent>(out).body.decode().type;
   };

   // The constants, as the Rust SDK and node have them
   CHECK(eventNotifyBit == std::uint64_t{1} << 58);
   CHECK(eventSpareBit == std::uint64_t{1} << 59);
   CHECK(eventMarkBits == std::uint64_t{0xf4} << 56);
   CHECK(eventRealKindBits == std::uint64_t{0x03} << 56);
   CHECK(eventMark(4) == ((std::uint64_t{1} << 58) | (std::uint64_t{4} << 60)));
   static_assert(eventMark(0) == std::uint64_t{0x04} << 56);
   static_assert(eventMark(15) == std::uint64_t{0xf4} << 56);
   // A step there is not is refused, not wrapped to "now". (As a constant
   // it does not compile; here it throws, in a service it aborts.)
   for (unsigned step : {16u, 17u, 31u, 32u, 0xffffffffu})
      CHECK_THROWS_WITH(eventMark(step), Catch::Matchers::ContainsSubstring("0 to 15"));
   // The steps, every one: THE SAME LIST IS IN THE RUST SDK'S TEST
   // (rust/psibase/src/history_event.rs,
   // a_marked_event_has_the_mark_in_the_top_byte_of_its_type). A change
   // here without the same change there is a disagreement of the two.
   CHECK(eventSoonSeconds == std::array<std::uint32_t, 16>{0, 5, 15, 30, 60, 120, 300, 600, 900,
                                                           1800, 3600, 7200, 21600, 43200, 86400,
                                                           0xffffffffu});
   for (std::size_t i = 1; i < eventSoonSeconds.size(); ++i)
      CHECK(eventSoonSeconds[i - 1] < eventSoonSeconds[i]);
   // The step of a type as a subscriber is sent it: nothing without the
   // notify bit (the Rust SDK's ui_event_soon)
   CHECK(eventSoon(1 | ui) == std::nullopt);
   CHECK(eventSoon(1 | soon(4)) == std::nullopt);
   CHECK(eventSoon(1 | ui | eventSpareBit | soon(4)) == std::nullopt);
   for (unsigned step = 0; step < 16; ++step)
      CHECK(eventSoon(1 | ui | eventMark(step)) == std::optional<unsigned>{step});
   // What a marked event's bytes are. THEY ARE PACKED BY THIS TEST'S OWN
   // ENCODER, not by the SDK's emitUiEventNotify (which needs a service's
   // host: test_emitted_events.cpp runs it on a chain). The Rust SDK's
   // test expects the same bytes of its encoder
   // (rust/psibase/src/history_event.rs).
   {
      auto bytes = packed({}, (1 << 3) | eventMark(4), "ABC", false,
                          {AccountNumber{0x09178f0000000000ull}});
      std::string hex;
      for (unsigned char c : bytes)
      {
         hex += "0123456789abcdef"[c >> 4];
         hex += "0123456789abcdef"[c & 15];
      }
      CHECK(hex ==
            "040004001100000200020000000000008f17091200000000000000000008000000000000441200414243");
   }

   // 1. On a PUBLIC UI event: dropped.
   CHECK(typeOf(EventKind::ui, packed({}, 1 | eventNotifyBit | soon(4), "x", true)) == (1 | ui));
   // ... and on an event for a key, and on a history event with named
   // readers.
   CHECK(typeOf(EventKind::ui, toGroup(1 | eventNotifyBit | soon(4))) == (1 | ui));
   CHECK(typeOf(EventKind::history, toAlice(1 | eventNotifyBit | soon(4))) == (1 | history));
   // 2. On a UI event with named readers: kept, with its how-soon bits,
   // every step.
   for (std::uint64_t step = 0; step < 16; ++step)
      CHECK(typeOf(EventKind::ui, toAlice(2 | eventNotifyBit | soon(step))) ==
            (2 | ui | eventNotifyBit | soon(step)));
   // 3. The how-soon bits without the notify bit: dropped.
   CHECK(typeOf(EventKind::ui, toAlice(4 | soon(15))) == (4 | ui));
   // 4. The spare bit: dropped, with the notify bit and without.
   CHECK(typeOf(EventKind::ui, toAlice(8 | eventSpareBit)) == (8 | ui));
   CHECK(typeOf(EventKind::ui, toAlice(8 | eventSpareBit | eventNotifyBit | soon(6))) ==
         (8 | ui | eventNotifyBit | soon(6)));
   // The kind bits a service writes are still not its to choose.
   CHECK(typeOf(EventKind::ui, toAlice(16 | history | eventNotifyBit)) ==
         (16 | ui | eventNotifyBit));
   // An unmarked event is as it was.
   CHECK(typeOf(EventKind::ui, toAlice(32)) == (32 | ui));

   // The kind is tested on the kinds there are: a mask cannot select by a
   // bit of the mark, and a marked event matches as its kind.
   const auto marked = ui | eventNotifyBit | soon(4) | 4;
   CHECK(eventMatches(marked, ui | 4));
   CHECK(eventMatches(marked, eventKindBits | 4));
   CHECK(!eventMatches(marked, history | 4));
   CHECK(!eventMatches(marked, eventNotifyBit | 4));
   CHECK(!eventMatches(marked, eventSoonBits | eventSpareBit | 4));
   CHECK(!eventMatches(marked, eventMarkBits | eventTypeBits));

   // What a subscriber is sent: the mark in the type, to the readers named
   // and to nobody else; a filter is not changed by it.
   UiEventDispatcher dispatcher;
   auto              alice  = std::make_shared<TestSink>();
   auto              bob    = std::make_shared<TestSink>();
   auto              byMark = std::make_shared<TestSink>();
   dispatcher.subscribe(alice,
                        subscription(account("alice"), {{account("tokens"), ui | eventTypeBits}}));
   dispatcher.subscribe(bob, subscription(account("bob"), {{account("tokens"), ~blockEventBit}}));
   // A mask of the mark's bits and no kind matches nothing.
   dispatcher.subscribe(byMark,
                        subscription(account("alice"),
                                     {{account("tokens"),
                                       eventMarkBits | eventSpareBit | eventTypeBits}}));
   auto block = makeBlock(2);
   block->append(account("tokens"), EventKind::ui, toAlice(1 | eventNotifyBit | soon(4)));
   block->append(account("tokens"), EventKind::ui, packed({}, 2 | eventNotifyBit | soon(4), "p", true));
   block->append(account("tokens"), EventKind::ui, toAlice(4));
   dispatch(dispatcher, *block);

   REQUIRE(alice->received.size() == 1);
   REQUIRE(alice->received[0].events.size() == 3);
   CHECK(alice->received[0].events[0].type == (1 | ui | eventNotifyBit | soon(4)));
   CHECK(text(alice->received[0].events[0]) == "x");
   CHECK(alice->received[0].events[1].type == (2 | ui));
   CHECK(text(alice->received[0].events[1]) == "p");
   CHECK(alice->received[0].events[2].type == (4 | ui));
   REQUIRE(bob->received.size() == 1);
   REQUIRE(bob->received[0].events.size() == 1);
   CHECK(bob->received[0].events[0].type == (2 | ui));
   CHECK(byMark->received.empty());
}

TEST_CASE("audience: a key that is not zero names a group, sent to nobody for now", "[uievents]")
{
   UiEventDispatcher dispatcher;
   auto              sink = std::make_shared<TestSink>();
   dispatcher.subscribe(sink, subscription(account("alice"), {{account("tokens"), ~0ull}}));

   auto keyed = [](std::uint8_t first)
   {
      EventKey key;
      key.key[0] = first;
      return psio::encode(psio::pssz{},
                          UiEvent{key, psio::nested<UiEventBody>::from(
                                           UiEventBody{{}, 1, std::vector<char>{'k'}})});
   };
   auto block = makeBlock(1);
   block->append(account("tokens"), EventKind::ui, keyed(0));  // public
   block->append(account("tokens"), EventKind::ui, keyed(1));  // a group
   dispatch(dispatcher, *block);
   REQUIRE(sink->received.size() == 1);
   CHECK(sink->received[0].events.size() == 1);
}

TEST_CASE("a socket is signed in per service", "[uievents]")
{
   UiEventDispatcher dispatcher;
   auto              sink = std::make_shared<TestSink>();
   // As alice for tokens, as nobody for symbol
   dispatcher.subscribe(sink, UiSubscription{{{account("tokens"), ~0ull, account("alice")},
                                              {account("symbol"), ~0ull, AccountNumber{}}}});

   auto block = makeBlock(1);
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "tokens private", false, {account("alice")}));
   block->append(account("symbol"), EventKind::ui, packed({}, 1, "symbol private", false, {account("alice")}));
   block->append(account("symbol"), EventKind::ui, packed({}, 1, "symbol public", true));
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "tokens public", true));
   dispatch(dispatcher, *block);

   REQUIRE(sink->received.size() == 1);
   std::vector<std::string> got;
   for (const auto& e : sink->received[0].events)
      got.push_back(text(e));
   CHECK(got == std::vector<std::string>{"tokens private", "symbol public", "tokens public"});
}

TEST_CASE("subscriptions of one socket: each event under the subscription it is for", "[uievents]")
{
   UiEventDispatcher dispatcher;
   auto              sink = std::make_shared<TestSink>();
   // The supervisor's socket: tokens read as alice (17), tokens read as bob
   // in another app (18), symbol read as nobody (19)
   dispatcher.subscribe(sink, UiSubscription{{
                                  {account("tokens"), ~0ull, account("alice"), 17},
                                  {account("tokens"), ~0ull, account("bob"), 18},
                                  {account("symbol"), ~0ull, AccountNumber{}, 19},
                              }});
   CHECK(dispatcher.subscribers() == 1);

   auto block = makeBlock(5);
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "to alice", false, {account("alice")}));
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "to bob", false, {account("bob")}));
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "public", true));
   block->append(account("symbol"), EventKind::ui, packed({}, 1, "symbol", true));
   dispatch(dispatcher, *block);

   std::map<std::uint32_t, std::vector<std::string>> bySub;
   for (const auto& r : sink->received)
      for (const auto& e : r.events)
         bySub[r.sub].push_back(text(e));
   CHECK(bySub[17] == std::vector<std::string>{"to alice", "public"});
   CHECK(bySub[18] == std::vector<std::string>{"to bob", "public"});
   CHECK(bySub[19] == std::vector<std::string>{"symbol"});

   // Replacing the set drops what is not named again: 17 is gone
   dispatcher.subscribe(sink, UiSubscription{{{account("tokens"), ~0ull, account("bob"), 23}}});
   sink->received.clear();
   auto next = makeBlock(6);
   next->append(account("tokens"), EventKind::ui, packed({}, 1, "to alice", false, {account("alice")}));
   next->append(account("tokens"), EventKind::ui, packed({}, 1, "to bob", false, {account("bob")}));
   dispatch(dispatcher, *next);
   REQUIRE(sink->received.size() == 1);
   CHECK(sink->received[0].sub == 23);
   CHECK(text(sink->received[0].events[0]) == "to bob");
}

TEST_CASE("hub: a subscription starts at the block after its query", "[uievents]")
{
   // A small stream (16 KiB), so that the test can fill it
   auto hub = std::make_shared<UiEventHub>(std::size_t{16} << 10);
   // The dispatch thread of this test: run when asked
   auto run = [&] { hub->pump(); };
   hub->start(UiEventHub::Mode::manual);

   Checksum256 ids[64] = {};
   for (int i = 0; i < 64; ++i)
      ids[i][0] = static_cast<std::uint8_t>(i + 1);
   auto publish = [&](BlockNum num, std::string_view data)
   {
      auto block      = hub->open();
      block->blockNum = num;
      block->blockId  = ids[num];
      block->previous = num ? ids[num - 1] : Checksum256{};
      block->append(account("tokens"), EventKind::ui, packed({}, 1, data, true));
      // Another service's, and one nobody may read: never replayed either
      block->append(account("symbol"), EventKind::ui, packed({}, 1, "other", true));
      block->append(account("tokens"), EventKind::ui, packed({}, 1, "private", false, {account("bob")}));
      hub->publish(std::move(block));
   };
   auto texts = [](const TestSink& sink)
   {
      std::vector<std::string> result;
      for (const auto& r : sink.received)
         for (const auto& e : r.events)
            result.push_back(std::to_string(r.block) + ":" + text(e));
      return result;
   };
   auto from = [](std::uint32_t sub, BlockNum from)
   { return UiSubscription{{{account("tokens"), ~0ull, AccountNumber{}, sub, from}}}; };

   // Somebody is subscribed (to something else): events are written
   auto somebody = std::make_shared<TestSink>();
   hub->subscribe(somebody, UiSubscription{{{account("nothing"), ~0ull}}});
   run();
   for (BlockNum n = 1; n <= 5; ++n)
      publish(n, "e" + std::to_string(n));
   run();

   // The query was answered at block 3, two blocks ago: 4 and 5 are
   // replayed, then it is live. No `subscribed`: the query's answer says
   // where it starts.
   auto late = std::make_shared<TestSink>();
   hub->subscribe(late, from(7, 4));
   run();
   CHECK(texts(*late) == std::vector<std::string>{"4:e4", "5:e5"});
   CHECK(late->subscribed.empty());
   publish(6, "e6");
   run();
   CHECK(texts(*late) == std::vector<std::string>{"4:e4", "5:e5", "6:e6"});
   CHECK(late->received[0].sub == 7);

   // The socket's set is given again with one more subscription (another
   // app was queried): 7 goes on and is not given 4 to 6 a second time
   hub->subscribe(late, UiSubscription{{{account("tokens"), ~0ull, AccountNumber{}, 7, 4},
                                        {account("symbol"), ~0ull, AccountNumber{}, 70, 6}}});
   run();
   CHECK(texts(*late) == std::vector<std::string>{"4:e4", "5:e5", "6:e6", "6:other"});
   hub->subscribe(late, from(7, 4));
   run();
   CHECK(texts(*late).size() == 4);

   // The query was answered at the head (6): nothing to replay
   auto current = std::make_shared<TestSink>();
   hub->subscribe(current, from(8, 7));
   run();
   CHECK(current->received.empty());

   // The query read block 8, which the dispatcher has not got to: blocks
   // 7 and 8 are in its answer already and are not sent
   auto ahead = std::make_shared<TestSink>();
   hub->subscribe(ahead, from(9, 9));
   run();
   publish(7, "e7");
   publish(8, "e8");
   publish(9, "e9");
   run();
   CHECK(texts(*ahead) == std::vector<std::string>{"9:e9"});
   CHECK(texts(*current) == std::vector<std::string>{"7:e7", "8:e8", "9:e9"});

   // Older than what stream memory still holds: told so, and sent nothing
   // for it
   const std::string pad(1500, '.');
   for (BlockNum n = 10; n <= 40; ++n)
   {
      publish(n, "e" + std::to_string(n) + pad);
      run();
   }
   auto old = std::make_shared<TestSink>();
   hub->subscribe(old, from(10, 12));
   run();
   CHECK(old->received.empty());
   REQUIRE(old->gaps.size() == 1);
   CHECK(old->gaps[0].first == 10);
   const auto oldest = old->gaps[0].second;
   CHECK(oldest > 12);
   CHECK(oldest <= 40);
   // The oldest still there is good
   auto edge = std::make_shared<TestSink>();
   hub->subscribe(edge, from(11, oldest));
   run();
   CHECK(edge->gaps.empty());
   CHECK(texts(*edge).size() == 41 - oldest);
   CHECK(texts(*edge).front().starts_with(std::to_string(oldest) + ":e" + std::to_string(oldest)));

   // A fork: what was kept is of the other fork and is not replayed
   Checksum256 other{};
   other[1] = 9;
   hub->headChanged(39, other);
   run();
   auto after = std::make_shared<TestSink>();
   hub->subscribe(after, from(12, 30));
   run();
   CHECK(after->received.empty());
   REQUIRE(after->gaps.size() == 1);
   CHECK(after->gaps[0].second == 40);

   hub->stop();
}

// EventsGap as a later version might declare it: one more member, optional,
// at the end
struct NewerGap
{
   std::uint32_t                sub    = 0;
   std::uint32_t                oldest = 0;
   std::optional<std::uint32_t> newest;
   PSIO_REFLECT(NewerGap, sub, oldest, newest)
};

namespace
{
   // The messages of doc/consensus/vectors/events-of-block.json: the value
   // of every "hex" member, in order
   std::vector<std::vector<char>> vectorMessages()
   {
      std::ifstream in{PSIBASE_EVENTS_OF_BLOCK_VECTORS, std::ios::binary};
      REQUIRE(in.good());
      std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
      std::vector<std::vector<char>> result;
      const std::string_view         key = "\"hex\": \"";
      for (auto at = text.find(key); at != std::string::npos; at = text.find(key, at))
      {
         at += key.size();
         const auto        end = text.find('"', at);
         std::vector<char> bytes;
         for (auto i = at; i + 1 < end; i += 2)
            bytes.push_back(static_cast<char>(std::stoi(text.substr(i, 2), nullptr, 16)));
         result.push_back(std::move(bytes));
      }
      return result;
   }
}  // namespace

TEST_CASE("the events message is the packed EventsOfBlock, written without building it", "[uievents]")
{
   struct Capture : UiEventSink
   {
      std::vector<std::vector<char>> messages;
      void uiSubscribed(BlockNum) override {}
      void uiReset(BlockNum, bool) override {}
      void uiGap(std::uint32_t, BlockNum) override {}
      bool uiEvents(const UiStreamEvents& events) override
      {
         // As a socket does: its runs copied out, the header, the bodies
         std::vector<char>          scratch, bodies, message;
         std::vector<std::uint32_t> sizes;
         for (const auto& run : events.runs)
            REQUIRE(copyRun(*events.stream, run, events.expires, scratch, sizes, bodies));
         auto size = eventsOfBlockHeader(message, events.block, events.sub, events.time, sizes);
         message.insert(message.end(), bodies.begin(), bodies.end());
         REQUIRE(message.size() == size);
         messages.push_back(std::move(message));
         return true;
      }
   };
   UiEventDispatcher dispatcher;
   auto              sink = std::make_shared<Capture>();
   dispatcher.subscribe(sink, UiSubscription{{{account("tokens"), ~0ull, AccountNumber{}, 17}}});

   // (the block, the subscription, the time and the events of the first
   // message of doc/consensus/vectors/events-of-block.json)
   auto block  = makeBlock(1234);
   block->time = 1766102400;
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "first", true));
   block->append(account("symbol"), EventKind::ui, packed({}, 1, "not this service", true));
   block->append(account("tokens"), EventKind::history, packed({}, 2, "", true));
   block->append(account("tokens"), EventKind::ui, packed({}, 4, std::string(300, 'z'), true));
   dispatch(dispatcher, *block);
   REQUIRE(sink->messages.size() == 1);

   // The same thing built as a value and packed by psio
   EventsOfBlock expected{1234, 17, {}, 1766102400};
   for (auto [kind, bit, data] :
        {std::tuple{EventKind::ui, 1ull, std::string("first")},
         std::tuple{EventKind::history, 2ull, std::string()},
         std::tuple{EventKind::ui, 4ull, std::string(300, 'z')}})
      expected.events.push_back(psio::nested<UiEventBody>::from(UiEventBody{
          account("tokens"), bit | eventKindBit(kind), std::vector<char>(data.begin(), data.end())}));
   CHECK(sink->messages[0] == psio::to_pssz(EventSocketMessage{expected}));

   // And both are the bytes every node and every host has: the shared
   // vector, written out by hand from the layout
   const auto vectors = vectorMessages();
   REQUIRE(vectors.size() == 2);
   CHECK(sink->messages[0] == vectors[0]);
   {
      // No events at all is a message too
      std::vector<char> none;
      auto              size = eventsOfBlockHeader(none, 5, 6, 7, {});
      CHECK(none.size() == size);
      CHECK(none == vectors[1]);
      CHECK(none == psio::to_pssz(EventSocketMessage{EventsOfBlock{5, 6, {}, 7}}));
   }

   // And it reads back as one
   REQUIRE(psio::validate_strict<EventSocketMessage>(psio::pssz{}, sink->messages[0]).ok());
   auto message = psio::from_pssz<EventSocketMessage>(sink->messages[0]);
   auto events  = std::get<EventsOfBlock>(message);
   CHECK(events.block == 1234);
   CHECK(events.sub == 17);
   CHECK(events.time == 1766102400);
   REQUIRE(events.events.size() == 3);
   CHECK(text(events.events[2].decode()).size() == 300);

   // The small ones are what they look like
   auto subscribed = psio::to_pssz(EventSocketMessage{EventsSubscribed{7}});
   // (which message, the size of its fixed part, the fields)
   CHECK(subscribed == std::vector<char>{0, 4, 7, 0, 0, 0});
   auto gap = psio::to_pssz(EventSocketMessage{EventsGap{3, 9}});
   CHECK(gap == std::vector<char>{4, 8, 3, 0, 0, 0, 9, 0, 0, 0});

   // Extensible: a later version adds an optional member at the end, and
   // this version reads what it knows of that; and reads its own as before
   auto newer = psio::to_pssz(NewerGap{3, 9, 40});
   REQUIRE(psio::validate_pssz<EventsGap>(newer).ok());
   auto read = psio::from_pssz<EventsGap>(newer);
   CHECK(read.sub == 3);
   CHECK(read.oldest == 9);
   auto record = std::span<const char>{gap}.subspan(1);
   REQUIRE(psio::validate_pssz<NewerGap>(record).ok());
   CHECK(!psio::from_pssz<NewerGap>(record).newest.has_value());
}

// The node's own event is the last of its block, and a block's messages go
// out in the order subscriptions first match: a socket that subscribes to
// the block event by itself gets it after everything else of that block, so
// it marks the block complete.
TEST_CASE("the block event is the last message of its block on a socket", "[uievents]")
{
   UiEventDispatcher dispatcher;
   auto              sink = std::make_shared<TestSink>();
   // As a supervisor does: the block event alone under 0, a query's
   // subscription per app. Listed with the block event first, to show the
   // order does not come from the order of the filters.
   dispatcher.subscribe(sink, UiSubscription{{
                                  {blockEventService, blockEventBit | eventKindBits, AccountNumber{}, 0},
                                  {account("tokens"), ~0ull, account("alice"), 17},
                                  {account("symbol"), ~0ull, account("alice"), 18},
                              }});
   for (BlockNum num = 1; num <= 3; ++num)
   {
      auto block = makeBlock(num);
      if (num != 2)
         block->append(account("symbol"), EventKind::ui, packed({}, 1, "s", true));
      if (num != 3)
         block->append(account("tokens"), EventKind::history, packed({}, 1, "t", false, {account("alice")}));
      // What ForkDb does before it publishes
      BlockHeader header;
      header.blockNum = num;
      block->append(blockEventService, EventKind::ui,
                    BlockContext::blockEvent(header, block->blockId));
      dispatch(dispatcher, *block);
   }
   std::vector<std::pair<BlockNum, std::uint32_t>> order;
   for (const auto& r : sink->received)
      order.push_back({r.block, r.sub});
   CHECK(order == std::vector<std::pair<BlockNum, std::uint32_t>>{
                      {1, 18}, {1, 17}, {1, 0}, {2, 17}, {2, 0}, {3, 18}, {3, 0}});
   // And it says which block
   auto last = sink->received.back();
   REQUIRE(last.events.size() == 1);
   CHECK(last.events[0].service == blockEventService);
   CHECK(last.events[0].type == (blockEventBit | eventKindBit(EventKind::ui)));
   auto event = psio::from_pssz<BlockEvent>(last.events[0].data);
   CHECK(event.blockNum == 3);
}

// The history indexer (gofractally/psibase#2311): the second reader of the
// event ring. The chain thread writes each event once, into the ring; the
// indexer's wait, on its own thread, copies the history events that were
// published into the region it registered. It is never skipped or written
// over, and the block waits for it at its end.
namespace
{
   // What the indexer's side read, as (service, bytes) in order
   struct RegionReader
   {
      std::mutex                                                mutex;
      std::vector<std::pair<std::uint64_t, std::string>>        seen;
      std::vector<std::string>                                  ends;  // per block
      std::uint32_t                                             regionSize = 4096;
      std::atomic<int>                                          restarts{0};
      // Does not read while set: an index that takes its time
      std::atomic<bool> hold{false};
      // Ends at once, with an error: an indexer that cannot run
      std::atomic<bool> fail{false};

      void operator()(psibase::EventIndexer& indexer, psibase::BlockNum, psibase::ConstRevisionPtr)
      {
         if (fail)
            throw std::runtime_error("the indexer cannot run");
         std::vector<char> region(regionSize);
         indexer.registerRegion(region.data(), regionSize);
         std::uint32_t consumed = 0;
         for (;;)
         {
            while (hold)
               std::this_thread::sleep_for(std::chrono::milliseconds{1});
            auto upTo = indexer.waitEvents(region.data(), consumed);
            if (upTo == psibase::EventIndexer::finished || upTo == psibase::EventIndexer::abandoned)
            {
               std::lock_guard l{mutex};
               ends.push_back(upTo == psibase::EventIndexer::finished ? "finished" : "abandoned");
               indexer.releaseRegion();
               return;
            }
            if (upTo == psibase::EventIndexer::restart)
            {
               ++restarts;
               consumed = 0;
               continue;
            }
            std::lock_guard l{mutex};
            while (consumed < upTo)
            {
               std::uint32_t size;
               std::uint64_t service;
               std::memcpy(&size, region.data() + consumed, 4);
               std::memcpy(&service, region.data() + consumed + 4, 8);
               seen.push_back({service, std::string(region.data() + consumed + 12, size)});
               consumed += 12 + size;
            }
         }
      }
      std::vector<std::string> bodies()
      {
         std::lock_guard          l{mutex};
         std::vector<std::string> got;
         for (auto& [service, body] : seen)
            got.push_back(body);
         return got;
      }
   };

   // A chain's ring, its indexer and the block being executed
   struct IndexedChain
   {
      std::shared_ptr<RegionReader> reader = std::make_shared<RegionReader>();
      std::shared_ptr<UiEventHub>   hub;
      psibase::EventIndexer         indexer{psibase::EventIndexer::Runner{
          [reader = reader](auto& i, auto n, auto r) { (*reader)(i, n, r); }}};
      std::unique_ptr<UiEventBlock> block;
      std::uint64_t                 indexing = 0;

      explicit IndexedChain(std::size_t ringBytes = std::size_t{1} << 20,
                            std::uint64_t lifetimeMs = 5000)
          : hub(std::make_shared<UiEventHub>(ringBytes, lifetimeMs))
      {
         // Every wait of the chain thread is bounded: a mistake here stops
         // the test with a message instead of hanging it
         indexer.waitLimit     = std::chrono::seconds{20};
         hub->indexWaitLimitMs = 20000;
         hub->start(UiEventHub::Mode::manual);
      }
      ~IndexedChain()
      {
         if (indexing)
            indexer.abandon(indexing);
      }
      void begin(BlockNum num)
      {
         block           = hub->open();
         block->blockNum = num;
         indexing        = indexer.begin(num, nullptr, *hub, *block);
      }
      void history(std::string_view body, std::string_view service = "alice")
      {
         block->append(AccountNumber{service}, EventKind::history, {body.data(), body.size()});
      }
      void ui(std::string_view body)
      {
         block->append(AccountNumber{"alice"}, EventKind::ui, {body.data(), body.size()});
      }
      void commit() { hub->stream(*block); }
      // What BlockContext::writeRevision does, and then ForkDb
      void finish()
      {
         hub->indexEnd(*block);
         indexer.finish(std::exchange(indexing, 0));
         block->blockId = idOf(static_cast<int>(block->blockNum));
         hub->publish(std::move(block));
      }
      void abandon()
      {
         indexer.abandon(std::exchange(indexing, 0));
         block.reset();
      }
   };
}  // namespace

TEST_CASE("the indexer reads a block's history events out of the ring, published ones only",
          "[indexer]")
{
   IndexedChain chain;
   auto&        reader = chain.reader;

   chain.begin(7);
   // A transaction that succeeds. Its UI event is not the indexer's, and
   // with no socket subscribed is not written at all; its history events
   // are written whether or not anybody is subscribed.
   chain.history("one");
   chain.ui("for sockets");
   chain.history("two", "bob");
   chain.commit();
   // One that fails: what it wrote is taken back, and is never seen
   auto mark = chain.block->mark();
   chain.history("never", "carol");
   chain.block->rollback(mark);
   chain.commit();
   // One that emits nothing publishes nothing, and one more that succeeds
   chain.commit();
   chain.history("three", "dave");
   chain.commit();
   // What was emitted outside a transaction is the block's at its end
   chain.history("four", "erin");
   chain.finish();
   // (five were written; the failed transaction's one was taken back)
   CHECK(chain.hub->counters.written.load() == 5);
   CHECK(chain.hub->counters.skipped.load() == 1);
   {
      std::lock_guard l{reader->mutex};
      REQUIRE(reader->seen.size() == 4);
      CHECK(reader->seen[0] == std::pair{AccountNumber{"alice"}.value, std::string{"one"}});
      CHECK(reader->seen[1] == std::pair{AccountNumber{"bob"}.value, std::string{"two"}});
      CHECK(reader->seen[2] == std::pair{AccountNumber{"dave"}.value, std::string{"three"}});
      CHECK(reader->seen[3].second == "four");
      CHECK(reader->ends == std::vector<std::string>{"finished"});
      reader->seen.clear();
   }
   // Between blocks nothing is indexed: history is not written for nobody
   CHECK(chain.hub->counters.indexedBlocks.load() == 1);
   CHECK(chain.hub->counters.indexEndWaits.load() == 1);

   // More than the region holds: it is filled again from its front, with
   // nothing lost and nothing out of order
   chain.begin(8);
   const std::string        big(900, 'x');
   std::vector<std::string> expected;
   for (int i = 0; i < 40; ++i)
   {
      auto body = std::to_string(i) + big;
      chain.history(body);
      expected.push_back(body);
      if (i % 3 == 2)
         chain.commit();
   }
   mark = chain.block->mark();
   chain.history("gone" + big);
   chain.block->rollback(mark);
   chain.finish();
   CHECK(reader->bodies() == expected);
   CHECK(reader->restarts.load() > 0);
}

TEST_CASE("a stalled indexer: the chain thread waits for it and never writes over what it has "
          "not read",
          "[indexer]")
{
   // 64 KiB of ring, and what is in it may be given back after 20 ms. The
   // indexer does not read for far longer than that while the chain emits
   // five times what the ring holds.
   IndexedChain chain{std::size_t{64} << 10, 20};
   auto&        reader = chain.reader;
   auto&        c      = chain.hub->counters;
   chain.begin(1);
   reader->hold = true;

   const std::string        big(1000, 'y');
   std::vector<std::string> expected;
   std::atomic<int>         emitted{0};
   std::thread              chainThread{[&]
                           {
                              for (int i = 0; i < 320; ++i)
                              {
                                 auto body = std::to_string(i) + big;
                                 chain.history(body);
                                 expected.push_back(body);
                                 chain.commit();
                                 emitted = i + 1;
                              }
                           }};
   std::this_thread::sleep_for(std::chrono::milliseconds{300});
   // It is waiting: it wrote what the ring holds and no more
   const int before = emitted;
   CHECK(before > 20);
   CHECK(before < 80);
   CHECK(chain.hub->ring().tail() <= chain.hub->indexCursor() + chain.hub->ring().capacity());
   // Between transactions it waited once, for the budget, and went on
   CHECK(c.indexLagExceeded.load() == 1);
   reader->hold = false;
   chain.hub->indexWake();
   chainThread.join();
   chain.finish();
   // Everything, in order, intact: nothing was written over or given back
   CHECK(reader->bodies() == expected);
   CHECK(c.indexRoomWaits.load() >= 1);
   CHECK(c.indexRoomWaitMicros.load() >= 150000);
   CHECK(reader->ends == std::vector<std::string>{"finished"});
   CHECK(chain.hub->ring().tail() > 4 * chain.hub->ring().capacity());

   // And at the end of a block the chain thread waits for the index
   // however long it takes
   chain.begin(2);
   reader->hold = true;
   chain.history("slow");
   chain.commit();
   const auto  start = std::chrono::steady_clock::now();
   std::thread release{[&]
                       {
                          std::this_thread::sleep_for(std::chrono::milliseconds{200});
                          reader->hold = false;
                       }};
   chain.finish();
   release.join();
   CHECK(std::chrono::steady_clock::now() - start >= std::chrono::milliseconds{190});
   CHECK(reader->bodies().back() == "slow");
}

TEST_CASE("ring memory that a reader has not read is not given back", "[indexer]")
{
   EventStream ring{std::size_t{4} << 20};
   const std::string body(1000, 'z');
   std::vector<std::uint64_t> at;
   for (int i = 0; i < 3000; ++i)
   {
      auto text = std::to_string(i) + body;
      at.push_back(ring.event(account("alice"), EventKind::history, {text.data(), text.size()}));
      ring.publish();
      // Time passes: everything is older than its lifetime at once
      if (i % 100 == 99)
         ring.release(1000 + i, 0, at[1500]);
   }
   ring.release(1000000, 0, at[1500]);
   ring.release(2000000, 0, at[1500]);
   // From the reader's cursor on every record is as it was written
   for (int i = 1500; i < 3000; ++i)
   {
      auto        text = std::to_string(i) + body;
      const char* p    = ring.at(at[i]);
      std::uint32_t size;
      std::memcpy(&size, p, 4);
      REQUIRE(size == EventStream::eventRecordSize(text.size()));
      REQUIRE(std::memcmp(p + streamRecordHeader, text.data(), text.size()) == 0);
   }
}

TEST_CASE("the indexer and blocks that are given up, replaced, or cannot be indexed",
          "[indexer]")
{
   IndexedChain chain{std::size_t{64} << 10};
   auto&        reader = chain.reader;
   const std::string big(1000, 'w');

   // A block that is dropped: the indexer is told, and the next block
   // starts clean
   chain.begin(8);
   chain.history("dropped");
   chain.commit();
   chain.history("not even published");
   chain.abandon();
   chain.begin(9);
   chain.history("kept");
   chain.finish();
   // (The indexer's thread may not have taken the dropped block up at
   // all: then it was never told of it.)
   auto finished = [&]
   {
      std::lock_guard l{reader->mutex};
      return std::count(reader->ends.begin(), reader->ends.end(), "finished");
   };
   CHECK(finished() == 1);
   CHECK(reader->ends.back() == "finished");
   CHECK(reader->bodies().back() == "kept");

   // Dropped while the indexer is busy with it: the chain thread waits
   // until the indexer has let go, and no longer
   chain.begin(10);
   chain.history("a");
   chain.commit();
   reader->hold = true;
   {
      std::thread release{[&]
                          {
                             std::this_thread::sleep_for(std::chrono::milliseconds{100});
                             reader->hold = false;
                          }};
      chain.abandon();
      release.join();
   }
   CHECK(finished() == 1);

   // Another block is begun in its place without the first being given up
   // (a fork is switched to): the first is given up then, and its handle
   // going later changes nothing
   chain.begin(11);
   chain.history("first fork");
   chain.commit();
   auto first      = std::move(chain.block);
   chain.begin(11);
   chain.history("second fork");
   chain.commit();
   first.reset();
   chain.history("more");
   chain.finish();
   {
      std::lock_guard l{reader->mutex};
      CHECK(std::count(reader->ends.begin(), reader->ends.end(), "finished") == 2);
      CHECK(reader->ends.back() == "finished");
      REQUIRE(reader->seen.size() >= 2);
      CHECK(reader->seen[reader->seen.size() - 2].second == "second fork");
      CHECK(reader->seen.back().second == "more");
      reader->seen.clear();
   }

   // An indexer that cannot run: the block is not held up for a reader
   // that is gone, however much it emits, and has no index
   reader->fail = true;
   chain.begin(12);
   for (int i = 0; i < 300; ++i)
   {
      chain.history(big);
      chain.commit();
   }
   chain.finish();
   reader->fail = false;
   CHECK(reader->bodies().empty());

   // A transaction that emits more than the whole ring holds cannot be
   // indexed. That is the node's failure, not the transaction's (whether
   // a transaction succeeds never depends on a node's ring): the node
   // says why and stops. Here, the test is told instead.
   CHECK(chain.hub->ringShortOf(8) == 0);
   CHECK(chain.hub->ringShortOf(65537) > chain.hub->ring().capacity());
   // (told once for each limit)
   CHECK(chain.hub->ringShortOf(65537) == 0);
   std::vector<std::string> fatal;
   chain.hub->onFatal = [&](const char* message) { fatal.push_back(message); };
   chain.begin(13);
   chain.history("before");
   chain.commit();
   auto mark = chain.block->mark();
   for (int i = 0; i < 100 && fatal.empty(); ++i)
      chain.history(big);
   REQUIRE(fatal.size() == 1);
   CHECK(fatal[0].find("event ring too small") != std::string::npos);
   // Nothing was written over meanwhile: what the indexer has is intact
   chain.block->rollback(mark);
   chain.history("after");
   chain.finish();
   CHECK(reader->bodies() == std::vector<std::string>{"before", "after"});

   // A destroyed chain with a block open does not hang
   chain.begin(14);
   chain.history("open");
}

// Sizing benchmark for delivering a block's events to sockets
// (gofractally/psibase#2311). Not a test of the node: a model of the socket
// thread's work per block, to see how many connections fit a time budget.
//
//   UiEventsTests "[stream-bench]"
//
// Two ways of handing a socket its events are timed:
//   shared: the events published since the last wake are copied ONCE into
//           stream memory; each socket is given one entry (pointer, size,
//           expiration) per contiguous run of records that are all its own.
//   copied: each socket is given its own copy of the bytes of its events.
// Two mixes of who gets what:
//   broadcast: every connection subscribes to one service's public events,
//           which alternate with another service's that nobody subscribes
//           to (so a socket's events are never adjacent: one entry each).
//   adjacent: the same, but all of the subscribed service's events of a
//           wake are next to each other (one entry per socket per wake).
//   private: each event is for one connection.
namespace
{
   struct StreamEntry
   {
      const char*   data;
      std::uint32_t size;
      std::uint32_t expires;
   };

   struct BenchSocket
   {
      static constexpr std::uint32_t capacity = 256;  // entries (the bench wraps)
      std::unique_ptr<StreamEntry[]> entries{new StreamEntry[capacity]};
      std::uint32_t                  head = 0;
      std::uint64_t                  pushed = 0;
      static constexpr std::uint32_t copyBytes = 4096;  // the copied design's buffer (wraps)
      std::unique_ptr<char[]>        copy;
      std::uint32_t                  copied = 0;
   };

   struct BenchResult
   {
      double        ms      = 0;
      std::uint64_t entries = 0;
   };

   enum class Mix
   {
      broadcast,
      adjacent,
      priv
   };

   BenchResult streamBench(std::uint32_t connections,
                           std::uint32_t events,
                           std::uint32_t size,
                           std::uint32_t wakes,
                           Mix           mix,
                           bool          shared)
   {
      std::vector<BenchSocket> sockets(connections);
      if (!shared)
         for (auto& s : sockets)
            s.copy.reset(new char[BenchSocket::copyBytes]);
      // The chain's region: `events` records of `size` bytes, alternating
      // between the subscribed service and another unless adjacent
      const std::uint32_t record = 12 + size;
      std::vector<char>   region(std::size_t{events} * 2 * record, 'e');
      // Stream memory: what is copied out of the region each wake
      std::vector<char> stream(region.size());
      const auto        start = std::chrono::steady_clock::now();
      std::uint32_t     at    = 0;  // records of the region published so far
      const auto        total = events * 2;
      std::uint32_t     next  = 0;  // private mix: whose turn
      for (std::uint32_t w = 0; w < wakes; ++w)
      {
         const auto upTo = static_cast<std::uint32_t>(std::uint64_t{total} * (w + 1) / wakes);
         if (shared)
            // one copy of what was published
            std::memcpy(stream.data() + std::size_t{at} * record,
                        region.data() + std::size_t{at} * record,
                        std::size_t{upTo - at} * record);
         const char* base = shared ? stream.data() : region.data();
         auto        give = [&](BenchSocket& s, const char* p, std::uint32_t n)
         {
            if (shared)
            {
               auto& last = s.entries[(s.head + BenchSocket::capacity - 1) % BenchSocket::capacity];
               if (s.pushed && last.data + last.size == p && last.expires == w)
                  last.size += n;  // a run: adjacent records merge
               else
               {
                  s.entries[s.head] = {p, n, w};
                  s.head            = (s.head + 1) % BenchSocket::capacity;
                  ++s.pushed;
               }
            }
            else
            {
               if (s.copied + n > BenchSocket::copyBytes)
                  s.copied = 0;
               std::memcpy(s.copy.get() + s.copied, p, std::min(n, BenchSocket::copyBytes));
               s.copied += std::min(n, BenchSocket::copyBytes);
               ++s.pushed;
            }
         };
         const auto half = at + (upTo - at) / 2;
         for (auto i = at; i < upTo; ++i)
         {
            // Which records are the subscribed service's
            const bool mine = mix == Mix::adjacent ? i < half : (i % 2 == 0);
            if (!mine)
               continue;
            const char* p = base + std::size_t{i} * record;
            if (mix == Mix::priv)
               give(sockets[next++ % connections], p, record);
            else
               for (auto& s : sockets)
                  give(s, p, record);
         }
         at = upTo;
      }
      BenchResult result;
      result.ms = std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - start)
                      .count();
      for (auto& s : sockets)
         result.entries += s.pushed;
      return result;
   }
}  // namespace

TEST_CASE("how many connections fit a block's budget", "[.][stream-bench]")
{
   const double budget = 50;  // ms a block
   std::printf("%-9s %7s %6s %5s %5s | %10s %12s | %10s | %s\n", "mix", "conns", "events", "size",
               "wakes", "shared ms", "entries", "copied ms", "conns within 50 ms (shared / copied)");
   for (auto mix : {Mix::broadcast, Mix::adjacent, Mix::priv})
      for (std::uint32_t events : {10u, 100u, 1000u, 10000u})
         for (std::uint32_t size : {64u, 256u, 2048u})
            for (std::uint32_t wakes : {1u, 10u, 100u})
            {
               if (wakes > events)
                  continue;
               double perConn[2]   = {0, 0};
               bool   measured     = false;
               for (std::uint32_t conns : {1000u, 10000u, 100000u})
               {
                  const auto deliveries =
                      mix == Mix::priv ? std::uint64_t{events} : std::uint64_t{events} * conns;
                  if (deliveries > 200'000'000)
                     continue;
                  // Best of three
                  BenchResult best[2];
                  for (int design = 0; design < 2; ++design)
                  {
                     best[design].ms = 1e18;
                     for (int run = 0; run < 3; ++run)
                     {
                        auto r = streamBench(conns, events, size, wakes, mix, design == 0);
                        if (r.ms < best[design].ms)
                           best[design] = r;
                     }
                     perConn[design] = best[design].ms / conns;
                  }
                  measured = true;
                  std::printf("%-9s %7u %6u %5u %5u | %10.3f %12llu | %10.3f |", mix == Mix::broadcast
                                                                                     ? "broadcast"
                                                                                     : mix == Mix::adjacent ? "adjacent" : "private",
                              conns, events, size, wakes, best[0].ms,
                              static_cast<unsigned long long>(best[0].entries), best[1].ms);
                  if (mix == Mix::priv)
                     std::printf(" any (work does not grow with connections)\n");
                  else
                     std::printf(" %.0f / %.0f\n", budget / perConn[0], budget / perConn[1]);
               }
               (void)measured;
            }
}

TEST_CASE("hub: a block reaches its subscribers a transaction at a time", "[uievents][stream]")
{
   auto                               hub = std::make_shared<UiEventHub>();
   // The dispatch thread of this test: run when asked
   auto run = [&] { hub->pump(); };
   hub->start(UiEventHub::Mode::manual);

   Checksum256 ids[16] = {};
   for (int i = 0; i < 16; ++i)
      ids[i][0] = static_cast<std::uint8_t>(i + 1);
   auto open = [&](BlockNum num, const Checksum256& previous)
   {
      auto block      = hub->open();
      block->blockNum = num;
      // (a time that says which block it is of)
      block->time     = 1000 + num;
      block->previous = previous;
      return block;
   };
   // What a transaction that succeeded does
   auto transaction = [&](UiEventBlock& block, std::string_view data)
   {
      block.append(account("tokens"), EventKind::ui, packed({}, 1, data, true));
      hub->stream(block);
   };
   // The block is finished and is the head: its own event comes last
   auto finish = [&](std::unique_ptr<UiEventBlock> block, const Checksum256& id)
   {
      block->blockId = id;
      block->append(account("tokens"), EventKind::ui, packed({}, 1, "end", true));
      hub->publish(std::move(block));
   };
   auto texts = [](const TestSink& sink)
   {
      std::vector<std::string> result;
      for (const auto& r : sink.received)
         for (const auto& e : r.events)
            result.push_back(std::to_string(r.block) + ":" + text(e));
      return result;
   };
   using Texts  = std::vector<std::string>;
   using Resets = std::vector<std::pair<BlockNum, bool>>;
   auto tokens  = [](std::uint32_t sub = 0, BlockNum from = 0)
   { return UiSubscription{{{account("tokens"), ~0ull, AccountNumber{}, sub, from}}}; };

   finish(open(10, {}), ids[0]);
   run();
   auto a = std::make_shared<TestSink>();
   hub->subscribe(a, tokens());
   // Subscribed to another service: is sent nothing of these blocks
   auto other = std::make_shared<TestSink>();
   hub->subscribe(other, UiSubscription{{{account("symbol"), ~0ull}}});
   run();

   // Each transaction's events are delivered when it has succeeded, not
   // when the block ends
   auto block = open(11, ids[0]);
   transaction(*block, "t1");
   run();
   CHECK(texts(*a) == Texts{"11:t1"});
   // With the block's time, which the block has from its start
   // (gofractally/psibase#2659)
   REQUIRE(a->received.size() == 1);
   CHECK(a->received[0].time == 1011);
   // Nothing new: nothing is published
   {
      const auto before = hub->ring().published();
      hub->stream(*block);
      CHECK(hub->ring().published() == before);
   }

   // A subscription that arrives in the middle of the block is given the
   // block from its start: one with no starting block,
   auto b = std::make_shared<TestSink>();
   hub->subscribe(b, tokens());
   // and one whose query was answered at the block before
   auto c = std::make_shared<TestSink>();
   hub->subscribe(c, tokens(5, 11));
   run();
   CHECK(b->subscribed == std::vector<BlockNum>{10});
   CHECK(texts(*b) == Texts{"11:t1"});
   CHECK(texts(*c) == Texts{"11:t1"});
   CHECK(c->subscribed.empty());

   // A transaction that failed: its events are rolled back and reach nobody
   auto mark = block->mark();
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "failed", true));
   block->rollback(mark);
   transaction(*block, "t2");
   run();
   CHECK(texts(*a) == Texts{"11:t1", "11:t2"});
   CHECK(texts(*b) == Texts{"11:t1", "11:t2"});
   CHECK(texts(*c) == Texts{"11:t1", "11:t2"});
   // Several messages for one block, in order, each under its subscription
   CHECK(a->received.size() == 2);
   CHECK(c->received[1].sub == 5);

   // The block's own event is the last of the block
   finish(std::move(block), ids[1]);
   run();
   CHECK(texts(*a) == Texts{"11:t1", "11:t2", "11:end"});
   CHECK(texts(*c) == Texts{"11:t1", "11:t2", "11:end"});
   CHECK(a->resets.empty());
   CHECK(other->received.empty());

   // A block that is given up after part of it was sent: exactly the
   // connections that were sent part of it are told to forget it
   block = open(12, ids[1]);
   transaction(*block, "gone");
   run();
   CHECK(texts(*a).back() == "12:gone");
   // d subscribes after the block is given up and never saw it
   block.reset();
   run();
   CHECK(a->resets == Resets{{11, false}});
   CHECK(b->resets == Resets{{11, false}});
   CHECK(c->resets == Resets{{11, false}});
   CHECK(other->resets.empty());
   auto d = std::make_shared<TestSink>();
   hub->subscribe(d, tokens(9, 12));
   run();
   CHECK(d->received.empty());

   // The block that takes its place
   block = open(12, ids[1]);
   transaction(*block, "kept");
   finish(std::move(block), ids[2]);
   run();
   CHECK(texts(*a).back() == "12:end");
   CHECK(texts(*d) == Texts{"12:kept", "12:end"});
   CHECK(a->resets.size() == 1);
   CHECK(d->resets.empty());

   // A block given up of which nobody was told (another's buffer is
   // streamed in its place): the same
   block = open(13, ids[2]);
   transaction(*block, "gone too");
   run();
   auto replacement = open(13, ids[2]);
   transaction(*replacement, "r1");
   run();
   CHECK(a->resets == Resets{{11, false}, {12, false}});
   CHECK(d->resets == Resets{{12, false}});
   CHECK(texts(*a).back() == "13:r1");
   // Word that the first was given up comes late and changes nothing
   block.reset();
   run();
   CHECK(a->resets.size() == 2);
   finish(std::move(replacement), ids[3]);
   run();
   CHECK(texts(*a).back() == "13:end");
   CHECK(a->resets.size() == 2);

   // A block that does not continue from the last finished one (a fork is
   // being switched to): nothing of it is sent until it is finished and
   // is the head. Then everyone reads again and is given it whole.
   const auto before = texts(*a).size();
   block             = open(13, ids[2]);
   transaction(*block, "f1");
   run();
   CHECK(texts(*a).size() == before);
   CHECK(a->resets.size() == 2);
   finish(std::move(block), ids[4]);
   run();
   CHECK(a->resets.back() == std::pair<BlockNum, bool>{12, false});
   CHECK(a->resets.size() == 3);
   CHECK(other->resets.size() == 1);
   CHECK(texts(*a).size() == before + 2);
   CHECK(texts(*a).back() == "13:end");
   CHECK(texts(*a)[before] == "13:f1");
   // And one of those that is given up was sent to nobody: nobody is told
   block = open(14, ids[2]);
   transaction(*block, "f2");
   run();
   block.reset();
   run();
   CHECK(a->resets.size() == 3);

   // The block after a fork switch streams again
   block = open(14, ids[4]);
   transaction(*block, "live");
   run();
   CHECK(texts(*a).back() == "14:live");
   finish(std::move(block), ids[5]);
   run();
   CHECK(a->resets.size() == 3);

   // The head moves while a block is being streamed on the old one:
   // everyone reads again, and again when that block finishes after all
   block = open(15, ids[5]);
   transaction(*block, "under");
   run();
   hub->headChanged(13, ids[3]);
   run();
   CHECK(a->resets.back() == std::pair<BlockNum, bool>{13, false});
   block.reset();
   run();
   CHECK(a->resets.size() == 4);

   hub->stop();
}

TEST_CASE("hub: a part written over before it was delivered", "[uievents][stream]")
{
   // The chain thread does not wait for the dispatch thread. If stream
   // memory comes all the way round before a part is delivered, nobody is
   // given any of the block, and everyone reads again when it is finished.
   auto hub = std::make_shared<UiEventHub>(std::size_t{16} << 10);
   // The dispatch thread of this test: run when asked
   auto run = [&] { hub->pump(); };
   hub->start(UiEventHub::Mode::manual);
   Checksum256 ids[4] = {};
   for (int i = 0; i < 4; ++i)
      ids[i][0] = static_cast<std::uint8_t>(i + 1);

   auto sink = std::make_shared<TestSink>();
   hub->subscribe(sink, UiSubscription{{{account("tokens"), ~0ull}}});
   run();

   auto block      = hub->open();
   block->blockNum = 1;
   const std::string big(1000, 'x');
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "first", true));
   hub->stream(*block);
   // The dispatch thread is behind while 40 KB more goes by
   for (int i = 0; i < 40; ++i)
   {
      block->append(account("tokens"), EventKind::ui, packed({}, 1, big, true));
      hub->stream(*block);
   }
   block->blockId = ids[0];
   hub->publish(std::move(block));
   run();
   // Whatever was still there is not sent on its own: the block has a hole
   CHECK(sink->received.empty());
   CHECK(sink->resets == std::vector<std::pair<BlockNum, bool>>{{1, false}});

   // The next block is delivered as usual
   block           = hub->open();
   block->blockNum = 2;
   block->previous = ids[0];
   block->blockId  = ids[1];
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "next", true));
   hub->publish(std::move(block));
   run();
   REQUIRE(sink->received.size() == 1);
   CHECK(sink->received[0].block == 2);
   hub->stop();
}

// ---------------------------------------------------------------------
// The ring, the chain thread's end of it and the dispatch thread
// (gofractally/psibase#2311)

// Counts what this program takes from the heap on a thread that asks
namespace
{
   thread_local bool          countHeap = false;
   std::atomic<std::uint64_t> heapCount{0};
   struct CountHeap
   {
      CountHeap() { countHeap = true; }
      ~CountHeap() { countHeap = false; }
   };
}  // namespace

void* operator new(std::size_t size)
{
   if (countHeap)
      heapCount.fetch_add(1, std::memory_order_relaxed);
   if (auto p = std::malloc(size ? size : 1))
      return p;
   throw std::bad_alloc{};
}
void* operator new[](std::size_t size)
{
   return operator new(size);
}
void* operator new(std::size_t size, std::align_val_t align)
{
   if (countHeap)
      heapCount.fetch_add(1, std::memory_order_relaxed);
   void* p = nullptr;
   if (::posix_memalign(&p, std::max(static_cast<std::size_t>(align), sizeof(void*)),
                        size ? size : 1) != 0)
      throw std::bad_alloc{};
   return p;
}
void* operator new[](std::size_t size, std::align_val_t align)
{
   return operator new(size, align);
}
void operator delete(void* p) noexcept
{
   std::free(p);
}
void operator delete[](void* p) noexcept
{
   std::free(p);
}
void operator delete(void* p, std::size_t) noexcept
{
   std::free(p);
}
void operator delete[](void* p, std::size_t) noexcept
{
   std::free(p);
}
void operator delete(void* p, std::align_val_t) noexcept
{
   std::free(p);
}
void operator delete[](void* p, std::align_val_t) noexcept
{
   std::free(p);
}
void operator delete(void* p, std::size_t, std::align_val_t) noexcept
{
   std::free(p);
}
void operator delete[](void* p, std::size_t, std::align_val_t) noexcept
{
   std::free(p);
}

namespace
{
   // A sink for tests with a dispatch thread: counts, under a lock
   struct ThreadSink : UiEventSink
   {
      std::mutex                             mutex;
      std::condition_variable                changed;
      std::vector<std::string>               texts;
      std::vector<std::pair<BlockNum, bool>> resets;
      std::vector<BlockNum>                  subscribed;
      // Does not return from uiEvents while set
      bool hold   = false;
      bool inside = false;
      // Takes nothing: its queue is full
      bool full = false;

      void uiSubscribed(BlockNum after) override
      {
         std::lock_guard l{mutex};
         subscribed.push_back(after);
         changed.notify_all();
      }
      void uiGap(std::uint32_t, BlockNum) override {}
      bool uiEvents(const UiStreamEvents& events) override
      {
         std::vector<char>          scratch, bodies;
         std::vector<std::uint32_t> sizes;
         bool                       copied = true;
         for (const auto& run : events.runs)
            copied = copied && copyRun(*events.stream, run, events.expires, scratch, sizes, bodies);
         std::unique_lock l{mutex};
         if (full)
            return false;
         std::size_t at = 0;
         if (copied)
            for (auto size : sizes)
            {
               auto body = psio::decode<UiEventBody>(
                   psio::pssz{}, std::span<const char>{bodies.data() + at, size});
               texts.push_back(std::to_string(events.block) + ":" + text(body));
               at += size;
            }
         inside = true;
         changed.notify_all();
         changed.wait(l, [&] { return !hold; });
         inside = false;
         return true;
      }
      void uiReset(BlockNum after, bool unsubscribed) override
      {
         std::lock_guard l{mutex};
         resets.push_back({after, unsubscribed});
         changed.notify_all();
      }
      std::vector<std::string> seen()
      {
         std::lock_guard l{mutex};
         return texts;
      }
      std::vector<std::pair<BlockNum, bool>> wasReset()
      {
         std::lock_guard l{mutex};
         return resets;
      }
   };

   Checksum256 idOf(int i)
   {
      Checksum256 id = {};
      id[0]          = static_cast<std::uint8_t>(i);
      id[1]          = static_cast<std::uint8_t>(i >> 8);
      id[31]         = 1;
      return id;
   }
   UiSubscription tokensFrom(BlockNum from = 0, std::uint32_t sub = 0)
   {
      return UiSubscription{{{account("tokens"), ~0ull, AccountNumber{}, sub, from}}};
   }
}  // namespace

TEST_CASE("chain thread: an emit and the end of a transaction take nothing from the heap",
          "[uievents][ring]")
{
   const auto event = packed({}, 1, std::string(1000, 'e'), true);
   const int  n     = 2000;
   for (int subscribers : {0, 1})
   {
      for (bool keepAll : {false, true})
      {
         INFO("subscribers: " << subscribers << ", every event kept: " << keepAll);
         auto hub     = std::make_shared<UiEventHub>(std::size_t{1} << 20);
         hub->keepAll = keepAll;
         // (However slow this machine is, the dispatch thread is waited
         // for: the test is of the heap, not of the budget)
         hub->lagBudgetMs = 60000;
         hub->start(UiEventHub::Mode::threaded);
         auto sink = std::make_shared<ThreadSink>();
         if (subscribers)
            hub->subscribe(sink, tokensFrom());
         hub->drain();

         auto block      = hub->open();
         block->blockNum = 5;
         // The block's first transaction, like every other
         heapCount.store(0);
         for (int i = 0; i < n; ++i)
         {
            CountHeap counting;
            auto      mark = block->mark();
            block->append(account("tokens"), EventKind::ui, event);
            block->append(account("tokens"), EventKind::history, event);
            if (i % 7 == 3)
               // One that failed
               block->rollback(mark);
            else
               hub->stream(*block);
         }
         CHECK(heapCount.load() == 0);
         block->blockId = idOf(5);
         hub->publish(std::move(block));
         hub->drain();
         const auto kept = static_cast<std::size_t>(n - (n + 3) / 7) * 2;
         if (subscribers)
            CHECK(sink->seen().size() == kept);
         if (subscribers || keepAll)
         {
            CHECK(hub->counters.written.load() == static_cast<std::uint64_t>(n) * 2);
            CHECK(hub->counters.skipped.load() == 0);
            // The ring went round several times meanwhile
            CHECK(hub->ring().tail() > 2 * hub->ring().capacity());
         }
         else
         {
            // No subscriber: nothing was copied, and only the block's end
            // is in the ring
            CHECK(hub->counters.written.load() == 0);
            CHECK(hub->counters.skipped.load() == static_cast<std::uint64_t>(n) * 2);
            CHECK(hub->ring().tail() < 1024);
         }
         CHECK(sink->wasReset().empty());
         hub->stop();
      }
   }
}

TEST_CASE("chain thread: with the indexer reading the ring, still nothing from the heap",
          "[uievents][ring][indexer]")
{
   const auto event = packed({}, 1, std::string(1000, 'e'), true);
   const int  n     = 2000;
   for (int subscribers : {0, 1})
   {
      INFO("subscribers: " << subscribers);
      auto reader = std::make_shared<RegionReader>();
      auto hub    = std::make_shared<UiEventHub>(std::size_t{1} << 20);
      psibase::EventIndexer indexer{psibase::EventIndexer::Runner{
          [reader](auto& i, auto num, auto r) { (*reader)(i, num, r); }}};
      indexer.waitLimit     = std::chrono::seconds{60};
      hub->indexWaitLimitMs = 60000;
      hub->lagBudgetMs      = 60000;
      hub->start(UiEventHub::Mode::threaded);
      auto sink = std::make_shared<ThreadSink>();
      if (subscribers)
         hub->subscribe(sink, tokensFrom());
      hub->drain();

      auto block      = hub->open();
      block->blockNum = 5;
      auto indexing   = indexer.begin(5, nullptr, *hub, *block);
      heapCount.store(0);
      for (int i = 0; i < n; ++i)
      {
         CountHeap counting;
         auto      mark = block->mark();
         block->append(account("tokens"), EventKind::ui, event);
         block->append(account("tokens"), EventKind::history, event);
         if (i % 7 == 3)
            block->rollback(mark);
         else
            hub->stream(*block);
      }
      CHECK(heapCount.load() == 0);
      hub->indexEnd(*block);
      indexer.finish(indexing);
      block->blockId = idOf(5);
      hub->publish(std::move(block));
      hub->drain();
      // The indexer was given every history event of the transactions
      // that succeeded, whether or not a socket was subscribed; the ring
      // went round meanwhile and nothing of it was lost
      const auto kept = static_cast<std::size_t>(n - (n + 3) / 7);
      CHECK(reader->bodies().size() == kept);
      CHECK(hub->ring().tail() > hub->ring().capacity());
      if (subscribers)
         CHECK(sink->seen().size() == 2 * kept);
      else
         // UI events were not written for nobody
         CHECK(hub->counters.skipped.load() == static_cast<std::uint64_t>(n));
      hub->stop();
   }
}

TEST_CASE("ring: it goes round with a transaction open, and a failed one is taken back across "
          "its end",
          "[uievents][ring]")
{
   // 32 KiB: a transaction of a few 1 KB events straddles the end often
   auto hub = std::make_shared<UiEventHub>(std::size_t{32} << 10);
   hub->start(UiEventHub::Mode::manual);
   auto sink = std::make_shared<TestSink>();
   hub->subscribe(sink, tokensFrom());
   hub->pump();

   std::mt19937             rng{12345};
   std::vector<std::string> expected;
   Checksum256              previous = {};
   int                      serial   = 0;
   for (BlockNum num = 1; num <= 30; ++num)
   {
      auto block      = hub->open();
      block->blockNum = num;
      block->previous = previous;
      for (int t = 0; t < 6; ++t)
      {
         auto                     mark = block->mark();
         std::vector<std::string> mine;
         const int                count = 1 + static_cast<int>(rng() % 5);
         for (int i = 0; i < count; ++i)
         {
            auto data = std::to_string(serial++) + std::string(rng() % 1500, '.');
            block->append(account("tokens"), EventKind::ui, packed({}, 1, data, true));
            mine.push_back(std::to_string(num) + ":" + data);
         }
         if (rng() % 4 == 0)
         {
            block->rollback(mark);
            continue;
         }
         hub->stream(*block);
         hub->pump();
         expected.insert(expected.end(), mine.begin(), mine.end());
      }
      block->blockId = idOf(static_cast<int>(num));
      previous       = block->blockId;
      hub->publish(std::move(block));
      hub->pump();
   }
   std::vector<std::string> got;
   for (const auto& r : sink->received)
      for (const auto& e : r.events)
         got.push_back(std::to_string(r.block) + ":" + text(e));
   CHECK(got == expected);
   CHECK(sink->resets.empty());
   CHECK(hub->counters.lapped.load() == 0);
   CHECK(hub->ring().tail() > 8 * hub->ring().capacity());
   hub->stop();
}

TEST_CASE("no subscriber: nothing is written; the first one is told to read again once, and is "
          "exact from then on",
          "[uievents][ring]")
{
   auto hub = std::make_shared<UiEventHub>();
   // (No grace after the last subscriber: this is about the moment itself)
   hub->idleGraceMs = 0;
   hub->start(UiEventHub::Mode::manual);
   auto open = [&](BlockNum num, const Checksum256& previous)
   {
      auto block      = hub->open();
      block->blockNum = num;
      block->previous = previous;
      return block;
   };
   auto transaction = [&](UiEventBlock& block, std::string_view data)
   {
      block.append(account("tokens"), EventKind::ui, packed({}, 1, data, true));
      hub->stream(block);
      hub->pump();
   };
   auto finish = [&](std::unique_ptr<UiEventBlock> block, int id)
   {
      block->blockId = idOf(id);
      block->append(account("tokens"), EventKind::ui, packed({}, 1, "end", true));
      hub->publish(std::move(block));
      hub->pump();
   };
   auto texts = [](const TestSink& sink)
   {
      std::vector<std::string> result;
      for (const auto& r : sink.received)
         for (const auto& e : r.events)
            result.push_back(std::to_string(r.block) + ":" + text(e));
      return result;
   };
   using Texts  = std::vector<std::string>;
   using Resets = std::vector<std::pair<BlockNum, bool>>;

   // Blocks go by with nobody subscribed: only their ends are in the ring
   auto block = open(10, {});
   transaction(*block, "unseen");
   finish(std::move(block), 10);
   CHECK(hub->counters.written.load() == 0);
   CHECK(hub->counters.skipped.load() == 2);

   // Block 11 has emitted when the first subscriptions arrive: a query
   // that was answered at block 10, and one with no starting block
   block = open(11, idOf(10));
   transaction(*block, "early");
   auto a = std::make_shared<TestSink>();
   auto b = std::make_shared<TestSink>();
   hub->subscribe(a, tokensFrom(11, 3));
   hub->subscribe(b, tokensFrom());
   hub->pump();
   CHECK(b->subscribed == std::vector<BlockNum>{10});
   // From here on everything is written, and sent as it comes: whoever
   // subscribes and then sends a transaction is sent its events
   // (gofractally/psibase#2451). The block has a hole all the same.
   transaction(*block, "late");
   CHECK(hub->counters.written.load() == 1);
   CHECK(texts(*a) == Texts{"11:late"});
   CHECK(texts(*b) == Texts{"11:late"});
   CHECK(a->resets.empty());
   finish(std::move(block), 11);
   // So they are told to read again, once, when the block is in what
   // they read
   CHECK(a->resets == Resets{{11, false}});
   CHECK(b->resets == Resets{{11, false}});
   CHECK(texts(*a) == Texts{"11:late", "11:end"});

   // Exact from the next block on
   block = open(12, idOf(11));
   transaction(*block, "t1");
   transaction(*block, "t2");
   finish(std::move(block), 12);
   CHECK(texts(*a) == Texts{"11:late", "11:end", "12:t1", "12:t2", "12:end"});
   CHECK(texts(*b) == Texts{"11:late", "11:end", "12:t1", "12:t2", "12:end"});
   CHECK(a->resets.size() == 1);

   // A block that had emitted nothing when its first subscriber arrived
   // is whole: no reset
   hub->unsubscribe(a.get());
   hub->unsubscribe(b.get());
   hub->pump();
   block = open(13, idOf(12));
   hub->stream(*block);
   auto c = std::make_shared<TestSink>();
   hub->subscribe(c, tokensFrom(13));
   hub->pump();
   transaction(*block, "first");
   finish(std::move(block), 13);
   CHECK(texts(*c) == Texts{"13:first", "13:end"});
   CHECK(c->resets.empty());

   // The last subscriber leaves in the middle of a block and another
   // comes: what was emitted between is missing, so it reads again
   block = open(14, idOf(13));
   transaction(*block, "seen");
   hub->unsubscribe(c.get());
   hub->pump();
   transaction(*block, "nobody");
   auto d = std::make_shared<TestSink>();
   hub->subscribe(d, tokensFrom(14));
   hub->pump();
   transaction(*block, "again");
   finish(std::move(block), 14);
   CHECK(d->resets == Resets{{14, false}});
   CHECK((texts(*d) == Texts{"14:again", "14:end"}) !=
         (texts(*d) == Texts{"14:seen", "14:again", "14:end"}));
   hub->stop();
}

TEST_CASE("dispatch thread: the chain thread waits for it one budget and no more; a sink that "
          "cannot take its events is dropped alone",
          "[uievents][ring]")
{
   auto hub         = std::make_shared<UiEventHub>(std::size_t{4} << 20);
   hub->lagBudgetMs = 50;
   hub->start(UiEventHub::Mode::threaded);
   auto slow = std::make_shared<ThreadSink>();
   auto good = std::make_shared<ThreadSink>();
   hub->subscribe(good, tokensFrom());
   hub->subscribe(slow, UiSubscription{{{account("symbol"), ~0ull}}});
   hub->drain();

   auto block      = hub->open();
   block->blockNum = 1;
   auto emit       = [&](AccountNumber service, std::string_view data)
   {
      block->append(service, EventKind::ui, packed({}, 1, data, true));
      hub->stream(*block);
   };
   // In step: the chain thread does not wait
   for (int i = 0; i < 100; ++i)
   {
      emit(account("tokens"), "t" + std::to_string(i));
      hub->drain();
   }
   CHECK(hub->counters.lagExceeded.load() == 0);

   // The dispatch thread is stuck in a sink
   {
      std::lock_guard l{slow->mutex};
      slow->hold = true;
   }
   emit(account("symbol"), "stuck");
   {
      std::unique_lock l{slow->mutex};
      slow->changed.wait(l, [&] { return slow->inside; });
   }
   const auto start = std::chrono::steady_clock::now();
   // This one finds the one before it unread: one wait of the budget
   emit(account("tokens"), "a");
   emit(account("tokens"), "b");
   const auto waited = std::chrono::steady_clock::now() - start;
   CHECK(waited >= std::chrono::milliseconds{45});
   CHECK(hub->counters.lagExceeded.load() == 1);
   // And is not held up again while the dispatch thread stays behind
   const auto again = std::chrono::steady_clock::now();
   for (int i = 0; i < 200; ++i)
      emit(account("tokens"), "c" + std::to_string(i));
   CHECK(std::chrono::steady_clock::now() - again < std::chrono::milliseconds{45});
   CHECK(hub->counters.lagExceeded.load() == 1);
   CHECK(hub->counters.lagWaits.load() >= 1);

   // It comes back and catches up: nothing was lost
   {
      std::lock_guard l{slow->mutex};
      slow->hold = false;
      slow->changed.notify_all();
   }
   hub->drain();
   CHECK(good->seen().size() == 302);
   CHECK(good->seen().back() == "1:c199");
   CHECK(good->wasReset().empty());

   // A sink whose queue is full: it alone is dropped, and told so
   {
      std::lock_guard l{slow->mutex};
      slow->full = true;
   }
   emit(account("symbol"), "too much");
   emit(account("tokens"), "fine");
   hub->drain();
   CHECK(slow->wasReset() == std::vector<std::pair<BlockNum, bool>>{{1, true}});
   CHECK(good->seen().back() == "1:fine");
   CHECK(good->wasReset().empty());
   // It is not subscribed any more
   emit(account("symbol"), "nobody");
   block->blockId = idOf(1);
   hub->publish(std::move(block));
   hub->drain();
   CHECK(slow->wasReset().size() == 1);
   hub->stop();
}

TEST_CASE("dispatch thread: written over by the chain thread, its subscribers read again",
          "[uievents][ring]")
{
   // 64 KiB of ring and a dispatch thread that is stuck while far more
   // than that is published
   auto hub         = std::make_shared<UiEventHub>(std::size_t{64} << 10);
   hub->lagBudgetMs = 1;
   hub->start(UiEventHub::Mode::threaded);
   auto sink  = std::make_shared<ThreadSink>();
   auto other = std::make_shared<ThreadSink>();
   hub->subscribe(sink, tokensFrom());
   hub->subscribe(other, UiSubscription{{{account("symbol"), ~0ull}}});
   hub->drain();

   auto block      = hub->open();
   block->blockNum = 1;
   {
      std::lock_guard l{sink->mutex};
      sink->hold = true;
   }
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "first", true));
   hub->stream(*block);
   {
      std::unique_lock l{sink->mutex};
      sink->changed.wait(l, [&] { return sink->inside; });
   }
   const std::string big(1000, 'x');
   for (int i = 0; i < 400; ++i)
   {
      block->append(account("tokens"), EventKind::ui, packed({}, 1, big, true));
      hub->stream(*block);
   }
   {
      std::lock_guard l{sink->mutex};
      sink->hold = false;
      sink->changed.notify_all();
   }
   block->blockId = idOf(1);
   hub->publish(std::move(block));
   hub->drain();
   CHECK(hub->counters.lapped.load() >= 1);
   // Everyone subscribed is told, when the block is in what they read
   CHECK(sink->wasReset() == std::vector<std::pair<BlockNum, bool>>{{1, false}});
   CHECK(other->wasReset() == std::vector<std::pair<BlockNum, bool>>{{1, false}});
   CHECK(sink->seen() == std::vector<std::string>{"1:first"});

   // And the next block is delivered as usual
   block           = hub->open();
   block->blockNum = 2;
   block->previous = idOf(1);
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "next", true));
   block->blockId = idOf(2);
   hub->publish(std::move(block));
   hub->drain();
   CHECK(sink->seen().back() == "2:next");
   CHECK(sink->wasReset().size() == 1);
   hub->stop();
}

// ---------------------------------------------------------------------
// How many subscribe, and who goes when the dispatch thread is behind
// (gofractally/psibase#2311)

namespace
{
   // A connection as the dispatcher sees it: how much waits in its queue
   struct QueueSink : TestSink
   {
      std::size_t backlog = 0;
      bool        refused = false;
      std::size_t uiBacklog() const override { return backlog; }
      void        uiRefused() override { refused = true; }
   };
}  // namespace

TEST_CASE("subscribers: the node takes so many; one more is refused and the others go on",
          "[uievents][limits]")
{
   auto hub            = std::make_shared<UiEventHub>();
   hub->maxSubscribers = 3;
   hub->idleGraceMs    = 0;
   hub->start(UiEventHub::Mode::manual);
   std::vector<std::shared_ptr<QueueSink>> sinks;
   for (int i = 0; i < 5; ++i)
   {
      sinks.push_back(std::make_shared<QueueSink>());
      hub->subscribe(sinks.back(), tokensFrom());
   }
   hub->pump();
   for (int i = 0; i < 5; ++i)
   {
      INFO("sink " << i);
      CHECK(sinks[i]->refused == (i >= 3));
      CHECK(sinks[i]->subscribed.size() == (i < 3 ? 1u : 0u));
   }
   CHECK(hub->counters.refused.load() == 2);
   // One that is subscribed may change what it is subscribed to
   hub->subscribe(sinks[0], tokensFrom(0, 4));
   hub->pump();
   CHECK(!sinks[0]->refused);

   auto block      = hub->open();
   block->blockNum = 1;
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "e", true));
   block->blockId = idOf(1);
   hub->publish(std::move(block));
   hub->pump();
   for (int i = 0; i < 5; ++i)
      CHECK(sinks[i]->received.size() == (i < 3 ? 1u : 0u));

   // One leaves: there is room for one more, and events are still wanted
   hub->unsubscribe(sinks[1].get());
   hub->subscribe(sinks[4], tokensFrom());
   hub->pump();
   CHECK(sinks[4]->subscribed.size() == 1);
   // The ones that were refused do not count as wanting events
   hub->unsubscribe(sinks[0].get());
   hub->unsubscribe(sinks[2].get());
   hub->unsubscribe(sinks[4].get());
   hub->pump();
   block           = hub->open();
   block->blockNum = 2;
   const auto before = hub->counters.written.load();
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "nobody", true));
   CHECK(hub->counters.written.load() == before);
   hub->stop();
}

TEST_CASE("dispatch thread over its budget: the connections with the most waiting go",
          "[uievents][limits]")
{
   auto hub         = std::make_shared<UiEventHub>();
   hub->lagBudgetMs = 20;
   hub->start(UiEventHub::Mode::manual);
   // 250 connections: a hundredth is two
   std::vector<std::shared_ptr<QueueSink>> sinks;
   for (int i = 0; i < 250; ++i)
   {
      sinks.push_back(std::make_shared<QueueSink>());
      hub->subscribe(sinks.back(), tokensFrom());
   }
   hub->pump();
   auto block      = hub->open();
   block->blockNum = 1;
   auto transaction = [&](std::string_view data)
   {
      block->append(account("tokens"), EventKind::ui, packed({}, 1, data, true));
      hub->stream(*block);
   };
   auto ended = [&]
   {
      std::vector<int> result;
      for (int i = 0; i < 250; ++i)
         if (!sinks[i]->resets.empty())
         {
            CHECK(sinks[i]->resets == std::vector<std::pair<BlockNum, bool>>{{1, true}});
            result.push_back(i);
         }
      return result;
   };

   // On time: nobody goes, whatever waits in their queues
   sinks[7]->backlog   = 900;
   sinks[100]->backlog = 500;
   sinks[30]->backlog  = 50;
   transaction("on time");
   hub->pump();
   CHECK(!hub->overloaded());
   CHECK(ended().empty());

   // Late: the two with the most waiting are ended as too slow, before
   // the transaction is handed out; the rest are given it and stay
   transaction("late");
   std::this_thread::sleep_for(std::chrono::milliseconds{40});
   hub->pump();
   CHECK(hub->overloaded());
   CHECK(ended() == std::vector<int>{7, 100});
   CHECK(hub->counters.shed.load() == 2);
   CHECK(sinks[30]->received.size() == 2);
   CHECK(sinks[0]->received.size() == 2);

   // Still late: the next one. A connection with nothing waiting is never
   // ended, however late this thread is
   transaction("late again");
   std::this_thread::sleep_for(std::chrono::milliseconds{40});
   hub->pump();
   CHECK(ended() == std::vector<int>{7, 30, 100});
   transaction("and again");
   std::this_thread::sleep_for(std::chrono::milliseconds{40});
   hub->pump();
   CHECK(hub->overloaded());
   CHECK(ended().size() == 3);
   CHECK(hub->counters.shed.load() == 3);

   // On time again: it is over
   transaction("in step");
   hub->pump();
   CHECK(!hub->overloaded());
   CHECK(sinks[0]->received.size() == 5);
   // The ones that were ended are sent nothing more
   CHECK(sinks[7]->received.size() == 1);
   CHECK(sinks[30]->received.size() == 2);

   // With no budget at all, whoever has anything waiting when a
   // transaction arrives is behind
   hub->lagBudgetMs    = 0;
   sinks[200]->backlog = 1;
   transaction("no budget");
   hub->pump();
   CHECK(ended() == std::vector<int>{7, 30, 100, 200});
   CHECK(sinks[0]->received.size() == 6);
   CHECK(sinks[0]->resets.empty());
   hub->stop();
}

TEST_CASE("subscribers: the count is of the sinks that are alive, however one ended",
          "[uievents][limits]")
{
   auto hub            = std::make_shared<UiEventHub>();
   hub->maxSubscribers = 1;
   hub->idleGraceMs    = 0;
   hub->start(UiEventHub::Mode::manual);
   // A subscription as a query makes it: with a starting block, so that
   // the sink is sent nothing until an event comes
   auto query = [](int sub) { return tokensFrom(1000, static_cast<std::uint32_t>(sub)); };
   for (int round = 0; round < 20; ++round)
   {
      INFO("round " << round);
      auto one = std::make_shared<QueueSink>();
      hub->subscribe(one, query(round + 1));
      hub->pump();
      CHECK(!one->refused);
      CHECK(hub->subscribers() == 1);
      // At the limit: one more is refused, and is not counted
      auto two = std::make_shared<QueueSink>();
      hub->subscribe(two, query(round + 1));
      hub->pump();
      CHECK(two->refused);
      CHECK(hub->subscribers() == 1);
      // The one that is counted ends, in one of the ways there are
      switch (round % 4)
      {
         case 0:  // it goes without a word (its peer went away)
            one.reset();
            break;
         case 1:  // it says so
            hub->unsubscribe(one.get());
            one.reset();
            break;
         case 2:  // it unsubscribes from everything and stays connected
            hub->subscribe(one, UiSubscription{});
            break;
         case 3:  // it says so twice, and its going races a request of its own
            hub->subscribe(one, query(round + 1));
            hub->unsubscribe(one.get());
            hub->unsubscribe(one.get());
            one.reset();
            break;
      }
      // And there is room for the next, at once
      auto three = std::make_shared<QueueSink>();
      hub->subscribe(three, query(round + 1));
      hub->pump();
      CHECK(!three->refused);
      CHECK(hub->subscribers() == 1);
      hub->unsubscribe(three.get());
      hub->pump();
      CHECK(hub->subscribers() == 0);
   }
   CHECK(hub->counters.refused.load() == 20);
   // A sink that went without a word is not what events are written for,
   // once a block has gone by
   auto ghost = std::make_shared<QueueSink>();
   hub->subscribe(ghost, tokensFrom());
   hub->pump();
   ghost.reset();
   auto block      = hub->open();
   block->blockNum = 1;
   block->blockId  = idOf(1);
   hub->publish(std::move(block));
   hub->pump();
   CHECK(hub->subscribers() == 0);
   block             = hub->open();
   block->blockNum   = 2;
   const auto before = hub->counters.written.load();
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "nobody", true));
   CHECK(hub->counters.written.load() == before);
   hub->stop();
}

TEST_CASE("after the last subscriber has gone, events are written a moment longer",
          "[uievents][limits]")
{
   auto hub         = std::make_shared<UiEventHub>();
   hub->idleGraceMs = 150;
   hub->start(UiEventHub::Mode::manual);
   Checksum256 previous = {};
   BlockNum    num      = 0;
   auto        open     = [&]
   {
      auto block      = hub->open();
      block->blockNum = ++num;
      block->previous = previous;
      return block;
   };
   auto finish = [&](std::unique_ptr<UiEventBlock> block)
   {
      block->blockId = idOf(static_cast<int>(num));
      previous       = block->blockId;
      hub->publish(std::move(block));
      hub->pump();
   };
   auto emit = [&](UiEventBlock& block, std::string_view data)
   {
      block.append(account("tokens"), EventKind::ui, packed({}, 1, data, true));
      hub->stream(block);
      hub->pump();
   };
   auto texts = [](const TestSink& sink)
   {
      std::vector<std::string> result;
      for (const auto& r : sink.received)
         for (const auto& e : r.events)
            result.push_back(std::to_string(r.block) + ":" + text(e));
      return result;
   };
   // Never anybody: nothing is written
   auto block = open();
   emit(*block, "nobody yet");
   CHECK(hub->counters.written.load() == 0);
   finish(std::move(block));

   auto a = std::make_shared<TestSink>();
   hub->subscribe(a, tokensFrom());
   hub->pump();
   block = open();
   emit(*block, "one");
   // The only subscriber leaves in the middle of the block, and another
   // comes a moment later: what was emitted between was written, the
   // block is whole, and nobody is told to read again
   hub->unsubscribe(a.get());
   hub->pump();
   CHECK(hub->subscribers() == 0);
   emit(*block, "between");
   auto b = std::make_shared<TestSink>();
   hub->subscribe(b, tokensFrom(num));
   hub->pump();
   emit(*block, "three");
   finish(std::move(block));
   CHECK(texts(*b) == std::vector<std::string>{"2:one", "2:between", "2:three"});
   CHECK(b->resets.empty());
   CHECK(hub->counters.skipped.load() == 1);

   // Longer than the moment with nobody: no more is written
   hub->unsubscribe(b.get());
   hub->pump();
   block = open();
   emit(*block, "in the moment");
   const auto written = hub->counters.written.load();
   std::this_thread::sleep_for(std::chrono::milliseconds{200});
   emit(*block, "after it");
   CHECK(hub->counters.written.load() == written);
   // and whoever comes now, in a block that has a hole, reads again
   auto c = std::make_shared<TestSink>();
   hub->subscribe(c, tokensFrom(num));
   hub->pump();
   emit(*block, "late");
   finish(std::move(block));
   CHECK(c->resets == std::vector<std::pair<BlockNum, bool>>{{3, false}});
   hub->stop();
}

TEST_CASE("a sink that was refused and only answers queries is not subscribed again",
          "[uievents][limits]")
{
   struct AnswerOnly : QueueSink
   {
      bool uiAnswerOnly() const override { return refused; }
   };
   auto hub            = std::make_shared<UiEventHub>();
   hub->maxSubscribers = 1;
   hub->idleGraceMs    = 0;
   hub->start(UiEventHub::Mode::manual);
   auto first = std::make_shared<QueueSink>();
   auto over  = std::make_shared<AnswerOnly>();
   hub->subscribe(first, tokensFrom());
   hub->subscribe(over, tokensFrom());
   hub->pump();
   CHECK(over->refused);
   CHECK(hub->subscribers() == 1);
   // Each query on it asks for its subscription again: not honoured, not
   // counted, not told anything, and not refused a second time
   hub->subscribe(over, tokensFrom(5, 2));
   hub->pump();
   CHECK(hub->counters.refused.load() == 1);
   // not even when there is room
   hub->unsubscribe(first.get());
   hub->pump();
   hub->subscribe(over, tokensFrom(5, 3));
   hub->pump();
   CHECK(hub->subscribers() == 0);
   CHECK(over->subscribed.empty());
   // and nothing is written for it
   auto block      = hub->open();
   block->blockNum = 1;
   block->append(account("tokens"), EventKind::ui, packed({}, 1, "nobody", true));
   CHECK(hub->counters.written.load() == 0);
   hub->stop();
}
