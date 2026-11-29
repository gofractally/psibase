#include <services/test/UiEmitter.hpp>

#include <psibase/DefaultTestChain.hpp>

#include <catch2/catch_all.hpp>

using namespace psibase;

// gofractally/psibase#2311: a test reads back what blocks emitted, as a node
// would deliver it, with TestChain::takeEvents.
namespace
{
   struct Seen
   {
      EventKind                  kind;
      std::uint64_t              bit;       // which of the service's events
      std::string                data;
      bool                       isPublic;
      std::vector<AccountNumber> readers;
      std::uint32_t              blockNum;
   };

   std::vector<Seen> read(const std::vector<EmittedEvent>& events)
   {
      std::vector<Seen> result;
      for (const auto& e : events)
      {
         REQUIRE(psio::validate_strict<UiEvent>(psio::pssz{}, e.event).ok());
         auto event = psio::from_pssz<UiEvent>(e.event);
         auto body  = event.body.decode();
         // The node says who emitted it and what kind it is
         CHECK(e.service == UiEmitter::service);
         CHECK(body.service == UiEmitter::service);
         CHECK((body.type & eventKindBits) == eventKindBit(static_cast<EventKind>(e.kind)));
         Seen seen{static_cast<EventKind>(e.kind), body.type & eventTypeBits,
                   std::string(body.data.begin(), body.data.end()), false, {}, e.blockNum};
         if (auto readers = std::get_if<EventReaders>(&event.audience))
            seen.readers = readers->accounts;
         else
            seen.isPublic = std::get<EventKey>(event.audience).isPublic();
         result.push_back(std::move(seen));
      }
      return result;
   }
}  // namespace

TEST_CASE("takeEvents: what blocks emitted, in order, by block")
{
   DefaultTestChain t;
   t.addService(UiEmitter::service, "UiEmitter.wasm");
   auto alice   = t.from(t.addAccount("alice"_a));
   auto emitter = alice.to<UiEmitter>();
   t.setAutoBlockStart(false);
   t.startBlock();
   // Whatever setting up the chain emitted is not this test's
   t.takeEvents();

   REQUIRE(emitter.pub(0, "hello").succeeded());
   REQUIRE(emitter.priv(1, std::vector<AccountNumber>{"alice"_a, "bob"_a}, "for two").succeeded());
   REQUIRE(emitter.hist(2, std::vector<AccountNumber>{}, "stored only").succeeded());
   // The block is still being built: nothing yet
   CHECK(t.takeEvents().empty());

   t.startBlock();
   auto first = read(t.takeEvents());
   REQUIRE(first.size() == 3);
   CHECK(first[0].kind == EventKind::ui);
   CHECK(first[0].bit == 1);
   CHECK(first[0].data == "hello");
   CHECK(first[0].isPublic);
   CHECK(first[1].bit == 2);
   CHECK(!first[1].isPublic);
   CHECK(first[1].readers == std::vector<AccountNumber>{"alice"_a, "bob"_a});
   CHECK(first[2].kind == EventKind::history);
   CHECK(first[2].bit == 4);
   CHECK(first[2].readers.empty());
   CHECK(!first[2].isPublic);
   CHECK(first[0].blockNum == first[2].blockNum);
   // Taken: not reported again
   CHECK(t.takeEvents().empty());

   // Two blocks at once, a failed transaction and bytes that are not an
   // event in between
   REQUIRE(emitter.mixed().succeeded());
   REQUIRE(emitter.fail("never").failed("as asked"));
   REQUIRE(emitter.raw(std::vector<char>{'\x00', '\xff', '\x00', '\xff'}).succeeded());
   t.startBlock();
   REQUIRE(emitter.pub(3, "next block").succeeded());
   t.startBlock();
   auto later = read(t.takeEvents());
   REQUIRE(later.size() == 5);
   std::vector<std::string> data;
   for (const auto& e : later)
      data.push_back(e.data);
   CHECK(data == std::vector<std::string>{"a", "b", "c", "d", "next block"});
   CHECK(later[0].kind == EventKind::ui);
   CHECK(later[1].kind == EventKind::history);
   CHECK(later[2].kind == EventKind::ui);
   CHECK(later[3].kind == EventKind::history);
   CHECK(later[0].blockNum == later[3].blockNum);
   CHECK(later[4].blockNum == later[0].blockNum + 1);
   CHECK(later[0].blockNum > first[0].blockNum);
}
