#include <services/system/SetCode.hpp>
#include <services/test/UiEmitter.hpp>
#include <services/user/Sites.hpp>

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
         // The transaction service's own notices are another test's
         if (e.service == blockEventService)
            continue;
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

// What a client that keeps copies of code and of site files (the supervisor
// keeps plugins) listens for instead of asking whether each is current.
TEST_CASE("code and site files announce their changes")
{
   DefaultTestChain t;
   auto             alice = t.from(t.addAccount("alice"_a));
   t.setAutoBlockStart(false);
   t.startBlock();
   t.takeEvents();

   t.addService(UiEmitter::service, "UiEmitter.wasm");
   std::vector<char> page{'h', 'i'};
   REQUIRE(alice.to<SystemService::Sites>()
               .storeSys(std::string{"/index.html"}, std::string{"text/html"},
                         std::optional<std::string>{}, page)
               .succeeded());
   REQUIRE(alice.to<SystemService::Sites>().remove(std::string{"/index.html"}).succeeded());
   t.startBlock();

   std::vector<SystemService::CodeChanged>     code;
   std::vector<SystemService::SiteFileChanged> files;
   for (const auto& e : t.takeEvents())
   {
      auto event = psio::from_pssz<UiEvent>(e.event);
      auto body  = event.body.decode();
      if (e.service == blockEventService)
         continue;
      // Both are public UI events
      CHECK(body.type == (eventKindBit(EventKind::ui) | 1));
      CHECK(std::get<EventKey>(event.audience).isPublic());
      if (e.service == SystemService::SetCode::service)
         code.push_back(psio::from_pssz<SystemService::CodeChanged>(body.data));
      else if (e.service == SystemService::Sites::service)
         files.push_back(psio::from_pssz<SystemService::SiteFileChanged>(body.data));
   }
   REQUIRE(code.size() == 1);
   CHECK(code[0].service == UiEmitter::service);
   CHECK(code[0].codeHash != Checksum256{});
   REQUIRE(files.size() == 2);
   CHECK(files[0].site == "alice"_a);
   CHECK(files[0].path == "/index.html");
   CHECK(files[0].contentHash == sha256(page.data(), page.size()));
   CHECK(files[1].site == "alice"_a);
   CHECK(files[1].path == "/index.html");
   CHECK(files[1].contentHash == Checksum256{});
}

TEST_CASE("an applied transaction is announced to the accounts it was applied as")
{
   DefaultTestChain t;
   t.addService(UiEmitter::service, "UiEmitter.wasm");
   auto alice = t.from(t.addAccount("alice"_a));
   t.setAutoBlockStart(false);
   t.startBlock();
   t.takeEvents();

   auto ok = alice.to<UiEmitter>().pub(0, "hello");
   REQUIRE(ok.succeeded());
   // A transaction that fails is in no block: nothing is said about it
   REQUIRE(alice.to<UiEmitter>().fail("never").failed("as asked"));
   t.startBlock();

   std::vector<UiEvent> applied;
   for (const auto& e : t.takeEvents())
      if (e.service == blockEventService)
      {
         CHECK(e.kind == static_cast<std::uint32_t>(EventKind::history));
         applied.push_back(psio::from_pssz<UiEvent>(e.event));
      }
   REQUIRE(applied.size() == 1);
   auto body = applied[0].body.decode();
   CHECK(body.type == (eventKindBit(EventKind::history) | transactionAppliedBit));
   // Private to the sender
   CHECK(std::get<EventReaders>(applied[0].audience).accounts ==
         std::vector<AccountNumber>{"alice"_a});
   CHECK(psio::from_pssz<TransactionApplied>(body.data).id != Checksum256{});
}
