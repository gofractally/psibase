#include <psibase/UiEvents.hpp>

#include <catch2/catch_test_macros.hpp>
#include <psio/pssz.hpp>

#include <map>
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
   };

   struct TestSink : UiEventSink
   {
      std::vector<BlockNum>                       subscribed;
      std::vector<Received>                       received;
      std::vector<std::pair<BlockNum, bool>>      resets;
      std::vector<bool>                           wasBitmap;
      bool                                        accept = true;
      // Blocks stay alive as long as a connection holds them
      std::vector<std::shared_ptr<const UiEventBlock>> held;

      void uiSubscribed(BlockNum after) override { subscribed.push_back(after); }
      bool uiEvents(const std::shared_ptr<const UiEventBlock>& block,
                    UiSelection                                selection) override
      {
         if (!accept)
            return false;
         Received r{block->blockNum, {}};
         selection.forEach(
             [&](std::uint32_t i)
             {
                auto body = block->body(i);
                REQUIRE(psio::validate_strict<UiEventBody>(psio::pssz{}, body).ok());
                r.events.push_back(psio::decode<UiEventBody>(psio::pssz{}, body));
             });
         REQUIRE(r.events.size() == selection.count);
         received.push_back(std::move(r));
         wasBitmap.push_back(selection.bitmap);
         held.push_back(block);
         return true;
      }
      void uiReset(BlockNum after, bool unsubscribed) override
      {
         resets.push_back({after, unsubscribed});
      }
   };

   std::string text(const UiEventBody& body)
   {
      return std::string(body.data.begin(), body.data.end());
   }

   std::shared_ptr<UiEventBlock> makeBlock(BlockNum num, std::uint32_t maxEvents = 8192)
   {
      auto block      = std::make_shared<UiEventBlock>(maxEvents);
      block->blockNum = num;
      return block;
   }
}  // namespace

TEST_CASE("UiEventBlock: one buffer, offsets, rollback", "[uievents]")
{
   UiEventBlock block{8192};
   CHECK(block.count() == 0);
   auto a = packed(account("x"), 1, "first", true);
   auto b = packed(account("x"), 2, "second, longer", true);
   block.append(account("tokens"), EventKind::ui, a);
   auto mark = block.mark();
   block.append(account("symbol"), EventKind::ui, b);
   REQUIRE(block.count() == 2);
   CHECK(block.caller(0) == account("tokens"));
   CHECK(block.caller(1) == account("symbol"));
   CHECK(std::ranges::equal(std::as_const(block).event(0), a));
   CHECK(std::ranges::equal(std::as_const(block).event(1), b));

   block.rollback(mark);
   REQUIRE(block.count() == 1);
   block.append(account("nft"), EventKind::ui, a);
   CHECK(block.caller(1) == account("nft"));
   CHECK(std::ranges::equal(std::as_const(block).event(1), a));

   block.clear();
   CHECK(block.count() == 0);
   block.append(account("tokens"), EventKind::ui, b);
   CHECK(std::ranges::equal(std::as_const(block).event(0), b));
}

TEST_CASE("UiEventBlock: a full block", "[uievents]")
{
   // Every event at its largest: about 21 MB
   UiEventBlock      block{8192};
   std::vector<char> big(maxUiEventSize);
   for (std::uint32_t i = 0; i < 8192; ++i)
   {
      std::memcpy(big.data(), &i, 4);
      block.append(account("tokens"), EventKind::ui, big);
   }
   REQUIRE(block.count() == 8192);
   for (std::uint32_t i : {0u, 1u, 4000u, 8191u})
   {
      std::uint32_t tag;
      auto          ev = std::as_const(block).event(i);
      REQUIRE(ev.size() == big.size());
      std::memcpy(&tag, ev.data(), 4);
      CHECK(tag == i);
   }
   block.clear();
   CHECK(block.count() == 0);
}

TEST_CASE("dispatch: the caller is the service, whatever the event claims", "[uievents]")
{
   UiEventDispatcher dispatcher;
   auto              sink = std::make_shared<TestSink>();
   dispatcher.subscribe(sink, subscription({}, {{account("tokens"), ~0ull}}));

   auto block = makeBlock(7);
   block->append(account("tokens"), EventKind::ui, packed(account("liar"), 1, "hello", true));
   dispatcher.dispatch(block);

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
   dispatcher.dispatch(block);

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
   dispatcher.dispatch(block);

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
   dispatcher.dispatch(block);
   // Whatever survived a flipped byte is still a well-formed body from
   // `tokens`: uiEvents checks each one.
   REQUIRE(sink->received.size() == 1);
   CHECK(sink->received[0].events.size() >= 1);
   for (const auto& e : sink->received[0].events)
      CHECK(e.service == account("tokens"));
}

TEST_CASE("dispatch: list or bitmap by how many are selected", "[uievents]")
{
   UiEventDispatcher dispatcher;
   auto              few  = std::make_shared<TestSink>();
   auto              edge = std::make_shared<TestSink>();
   auto              many = std::make_shared<TestSink>();
   dispatcher.subscribe(few, subscription(account("few"), {{account("tokens"), ~0ull}}));
   dispatcher.subscribe(edge, subscription(account("edge"), {{account("tokens"), ~0ull}}));
   dispatcher.subscribe(many, subscription(account("many"), {{account("tokens"), ~0ull}}));

   // 4000 events: the bitmap is 63 words, which a list reaches at 249 events
   const std::uint32_t                   n = 4000;
   auto                                  block = makeBlock(1);
   std::map<std::string, std::vector<std::uint32_t>> expected;
   std::mt19937                          rng{777};
   for (std::uint32_t i = 0; i < n; ++i)
   {
      std::vector<AccountNumber> audience;
      if (i % 1000 == 3)
      {
         audience.push_back(account("few"));
         expected["few"].push_back(i);
      }
      if (i % 16 == 5 && expected["edge"].size() < 249)
      {
         audience.push_back(account("edge"));
         expected["edge"].push_back(i);
      }
      if (rng() % 3 != 0)
      {
         audience.push_back(account("many"));
         expected["many"].push_back(i);
      }
      block->append(account("tokens"), EventKind::ui, packed({}, 1, std::to_string(i), false, audience));
   }
   dispatcher.dispatch(block);

   auto check = [&](const TestSink& sink, const std::string& name, bool bitmap)
   {
      REQUIRE(sink.received.size() == 1);
      CHECK(sink.wasBitmap[0] == bitmap);
      std::vector<std::uint32_t> got;
      for (const auto& e : sink.received[0].events)
         got.push_back(static_cast<std::uint32_t>(std::stoul(text(e))));
      CHECK(got == expected[name]);
   };
   CHECK(expected["edge"].size() == 249);
   CHECK(!UiSelection::useBitmap(248, n));
   CHECK(UiSelection::useBitmap(249, n));
   check(*few, "few", false);
   check(*edge, "edge", true);
   check(*many, "many", true);
   // Exactly sized: 4 list entries (1 word) and two bitmaps
   CHECK(block->selections.size() == 1 + 2 * UiSelection::bitmapWords(n));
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
      dispatcher.dispatch(block);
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
   CHECK(hub->open(8192) == nullptr);

   // The dispatch thread of this test: run when asked
   std::vector<std::function<void()>> queue;
   auto                               run = [&]
   {
      while (!queue.empty())
      {
         auto f = std::move(queue.front());
         queue.erase(queue.begin());
         f();
      }
   };
   hub->start([&](std::function<void()> f) { queue.push_back(std::move(f)); });
   REQUIRE(hub->enabled());

   Checksum256 ids[6] = {};
   for (int i = 0; i < 6; ++i)
      ids[i][0] = static_cast<std::uint8_t>(i + 1);
   auto publish = [&](BlockNum num, const Checksum256& id, const Checksum256& previous,
                      std::string_view text)
   {
      auto block = hub->open(8192);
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

   // Buffers come back when the connections let go of them, and are reused
   sink->held.clear();
   auto again = hub->open(8192);
   REQUIRE(again);
   CHECK(again->count() == 0);
   CHECK(again->selections.empty());
   // A different limit: a different buffer
   auto other = hub->open(100);
   REQUIRE(other);
   CHECK(other->maxEvents() == 100);

   hub->unsubscribe(sink.get());
   run();
   publish(14, ids[0], ids[5], "d");
   run();
   CHECK(sink->received.size() == 4);

   hub->stop();
   CHECK(hub->open(8192) == nullptr);
   hub->headChanged(1, ids[0]);
   CHECK(queue.empty());
}

// What a client parses (programs/psinode/tests/test_ui_events.py does):
// a packed UiEventBody is the service, the type, the 2-byte position of the
// data from the start of the body, and the data. Two bytes because the data
// is bounded (maxUiEventData).
TEST_CASE("the bytes of a UiEventBody", "[uievents]")
{
   static_assert(psio::auto_pssz_width_v<UiEventBody> == 2);
   static_assert(psio::auto_pssz_width_v<UiEvent> == 2);
   std::string_view text  = "hello";
   auto             bytes = psio::encode(
       psio::pssz{}, UiEventBody{account("tokens"), 4, std::vector<char>(text.begin(), text.end())});
   REQUIRE(bytes.size() == 8 + 8 + 2 + text.size());
   std::uint64_t service, type;
   std::uint16_t offset;
   std::memcpy(&service, bytes.data(), 8);
   std::memcpy(&type, bytes.data() + 8, 8);
   std::memcpy(&offset, bytes.data() + 16, 2);
   CHECK(service == account("tokens").value);
   CHECK(type == 4);
   CHECK(offset == 18);
   CHECK(std::string_view{bytes.data() + offset, bytes.size() - offset} == text);

   // The whole event: two 2-byte offsets, the audience (which form, one
   // offset, the accounts), the body
   auto event = packed({}, 4, text, false, {account("alice"), account("bob")});
   CHECK(event.size() == 2 + 2 + 1 + 2 + 2 * 8 + bytes.size());
   // To a key: the 32 bytes of the key in place of the list
   CHECK(packed({}, 4, text, true).size() == 2 + 2 + 1 + 32 + bytes.size());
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
      std::vector<char> body(18 + dataSize, 'd');
      std::uint64_t     type   = 1;
      std::uint16_t     offset = 18;
      std::memset(body.data(), 0, 8);
      std::memcpy(body.data() + 8, &type, 8);
      std::memcpy(body.data() + 16, &offset, 2);
      // [u16 audience at][u16 body at][u8 readers][u16 accounts at][accounts]
      std::vector<char> event(7 + accounts * 8);
      std::uint16_t     audienceAt = 4;
      std::uint16_t     bodyAt     = static_cast<std::uint16_t>(event.size());
      std::uint16_t     accountsAt = 2;
      std::memcpy(event.data(), &audienceAt, 2);
      std::memcpy(event.data() + 2, &bodyAt, 2);
      event[4] = 0;
      std::memcpy(event.data() + 5, &accountsAt, 2);
      for (std::size_t i = 0; i < accounts; ++i)
      {
         auto value = AccountNumber{"alice"}.value;
         std::memcpy(event.data() + 7 + i * 8, &value, 8);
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
   dispatcher.dispatch(block);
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
   CHECK(block->history() == std::vector<std::uint16_t>{1, 2});
   dispatcher.dispatch(block);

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

   // A failed transaction's history events leave the list too
   auto second = makeBlock(2);
   second->append(account("tokens"), EventKind::history, packed({}, 1, "kept", true));
   second->append(account("tokens"), EventKind::ui, packed({}, 1, "gone", true));
   second->append(account("tokens"), EventKind::history, packed({}, 1, "gone too", true));
   second->rollbackTo(1);
   CHECK(second->history() == std::vector<std::uint16_t>{0});
   CHECK(second->count() == 1);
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
   dispatcher.dispatch(block);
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
   dispatcher.dispatch(block);

   REQUIRE(sink->received.size() == 1);
   std::vector<std::string> got;
   for (const auto& e : sink->received[0].events)
      got.push_back(text(e));
   CHECK(got == std::vector<std::string>{"tokens private", "symbol public", "tokens public"});
}
