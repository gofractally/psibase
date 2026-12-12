// What `trade` writes by hand (TradeWire.hpp) against what the platform's
// encoder writes for the reflected records, and the bytes of the action an
// index service is given. No chain is needed.
//
// (A file of its own: psibase/indexRequests.hpp and psibase/serveGraphQL.hpp,
// which the tester includes, both define psibase::IndexArgs and cannot be
// included together.)

#include <catch2/catch_all.hpp>
#include <psibase/AccountNumber.hpp>
#include <psibase/UiEvent.hpp>
#include <psibase/indexRequests.hpp>
#include <psio/pssz.hpp>
#include <services/user/Trade.hpp>
#include <services/user/TradeWire.hpp>

using namespace psibase;
using namespace UserService::TradeNs;

namespace
{
   const u128 wideA = (u128{0x0123456789abcdefull} << 64) | 0xfedcba9876543210ull;
   const u128 wideB = (u128{0x7fffffffffffffffull} << 64) | 0x8000000000000001ull;

   template <std::size_t N>
   std::vector<char> upTo(const char (&buf)[N], const char* end)
   {
      REQUIRE(end <= buf + N);
      return std::vector<char>(buf, end);
   }
}  // namespace

TEST_CASE("wire: an event's data is the platform's packing of its record", "[wire]")
{
   const auto    alice = AccountNumber{"alice"};
   const auto    price = priceKey(801, -3);
   const GenRow  gen{.s = wideA, .acc = wideB, .r = 0x1122334455667788ull, .g = 0xa1b2c3d4, .n = 77};
   MarketRow     mk;
   mk.x     = 0x0102030405060708ull;
   mk.y     = 0x1112131415161718ull;
   mk.t     = 0x2122232425262728ull;
   mk.fx    = 0x3132333435363738ull;
   mk.fy    = 0x4142434445464748ull;
   mk.base  = 5;
   mk.quote = 6;
   OrderRow o;
   o.s      = wideB;
   o.acc0   = wideA;
   o.owner  = alice.value;
   o.taken  = 0x5152535455565758ull;
   o.market = 0x61626364;
   o.g      = 0x71727374;
   o.level  = (std::uint32_t{1} << 24) | priceKey(1023, -64);

   {
      char buf[Wire::marketCreatedSize];
      CHECK(upTo(buf, Wire::marketCreated(buf, 0x01020304, 0x05060708, 0x090a0b0c)) ==
            psio::to_pssz(MarketCreated{0x01020304, 0x05060708, 0x090a0b0c}));
   }
   {
      char buf[Wire::poolChangedSize];
      CHECK(upTo(buf, Wire::poolChanged(buf, 0x01020304, mk)) ==
            psio::to_pssz(PoolChanged{0x01020304, mk.x, mk.y, mk.t, mk.fx, mk.fy}));
   }
   {
      char buf[Wire::levelChangedSize];
      CHECK(upTo(buf, Wire::levelChanged(buf, 0x01020304, 1, price, gen, true)) ==
            psio::to_pssz(LevelChanged{0x01020304, 1, 801, -3, gen.g, gen.r, gen.s, gen.acc, true}));
      CHECK(upTo(buf, Wire::levelChanged(buf, 9, 0, priceKey(512, 64), gen, false)) ==
            psio::to_pssz(LevelChanged{9, 0, 512, 64, gen.g, gen.r, gen.s, gen.acc, false}));
   }
   {
      char buf[Wire::balanceChangedSize];
      CHECK(upTo(buf, Wire::balanceChanged(buf, alice.value, 0x01020304, mk.x)) ==
            psio::to_pssz(BalanceChanged{alice, 0x01020304, mk.x}));
   }
   {
      char buf[Wire::orderChangedSize];
      CHECK(upTo(buf, Wire::orderChanged(buf, 0x8182838485868788ull, o, 0x9192939495969798ull, true)) ==
            psio::to_pssz(OrderChanged{alice, 0x8182838485868788ull, o.market, 1, 1023, -64, o.g, o.s,
                                       o.acc0, 0x9192939495969798ull, true}));
   }
   {
      char buf[Wire::poolShareChangedSize];
      CHECK(upTo(buf, Wire::poolShareChanged(buf, alice.value, 0x01020304, mk.y)) ==
            psio::to_pssz(PoolShareChanged{alice, 0x01020304, mk.y}));
   }
   const TradedRec   t{0x01020304, 1, mk.x, mk.y, mk.t, mk.fx, 0x0a0b0c0d};
   const ActivityRec a{alice.value, 0x01020304, 8, 0x05060708, mk.x, mk.y, mk.t, mk.fx, mk.fy};
   {
      char buf[Wire::tradedSize];
      const auto packed = psio::to_pssz(Traded{t.market, t.side, t.base, t.quote, t.fee, t.poolBase, t.legs});
      CHECK(upTo(buf, Wire::traded(buf, t)) == packed);
      TradedRec back;
      REQUIRE(Wire::readTraded(packed.data(), packed.size(), back));
      CHECK((back.market == t.market && back.side == t.side && back.base == t.base &&
             back.quote == t.quote && back.fee == t.fee && back.poolBase == t.poolBase &&
             back.legs == t.legs));
   }
   {
      char buf[Wire::activitySize];
      const auto packed = psio::to_pssz(
          Activity{alice, a.market, a.kind, a.token, a.amount, a.base, a.quote, a.fee, a.order});
      CHECK(upTo(buf, Wire::activity(buf, a)) == packed);
      ActivityRec back;
      REQUIRE(Wire::readActivity(packed.data(), packed.size(), back));
      CHECK((back.account == a.account && back.market == a.market && back.kind == a.kind &&
             back.token == a.token && back.amount == a.amount && back.base == a.base &&
             back.quote == a.quote && back.fee == a.fee && back.order == a.order));
   }
}

TEST_CASE("wire: the envelope of an event is the platform's UiEvent", "[wire]")
{
   const auto              alice = AccountNumber{"alice"};
   const std::vector<char> data{'\x01', '\x02', '\x03', '\x04', '\x05'};
   {
      char  buf[Wire::personalEnvelope + 8];
      char* at = Wire::personal(buf, alice.value, EventBit::orderChanged);
      CHECK(at == buf + Wire::personalEnvelope);
      std::memcpy(at, data.data(), data.size());
      UiEvent event{
          .audience = EventReaders{{alice}},
          .body     = psio::nested<UiEventBody>::from(
              UiEventBody{AccountNumber{}, std::uint64_t{1} << EventBit::orderChanged, data}),
      };
      CHECK(upTo(buf, at + data.size()) == psio::to_pssz(event));
   }
   {
      char  buf[Wire::publicEnvelope + 8];
      char* at = Wire::everyone(buf, EventBit::traded);
      CHECK(at == buf + Wire::publicEnvelope);
      std::memcpy(at, data.data(), data.size());
      UiEvent event{
          .audience = EventKey{},
          .body     = psio::nested<UiEventBody>::from(
              UiEventBody{AccountNumber{}, std::uint64_t{1} << EventBit::traded, data}),
      };
      CHECK(upTo(buf, at + data.size()) == psio::to_pssz(event));
   }
   // The largest event of the service is far inside what the platform allows
   CHECK(Wire::largestData <= maxUiEventData);
   CHECK(Index::requestWithTrade <= maxUiEventSize);
}

TEST_CASE("wire: the index request where the index service reads it", "[wire]")
{
   const ActivityRec a{AccountNumber{"alice"}.value, 3, 8, 0, 0, 500, 600, 7, 0};
   const TradedRec   t{3, 1, 500, 600, 7, 100, 2};
   for (bool traded : {false, true})
   {
      std::vector<char> request(traded ? Index::requestWithTrade : Index::requestSize);
      char*             end = Wire::activity(request.data(), a);
      if (traded)
         end = Wire::traded(end, t);
      REQUIRE(end == request.data() + request.size());

      const IndexArgs args{AccountNumber{"trade"}, {}, request, 0x01020304, Index::gas, 0x05060708, {}};
      const auto      action = psio::to_pssz(indexAction(Trade::indexService, args));
      const auto      load32 = [&](std::uint32_t at)
      {
         std::uint32_t v;
         std::memcpy(&v, action.data() + at, 4);
         return v;
      };
      const auto load64 = [&](std::uint32_t at)
      {
         std::uint64_t v;
         std::memcpy(&v, action.data() + at, 8);
         return v;
      };
      REQUIRE(action.size() == Index::fixedEnd + 1 + request.size());
      CHECK(load64(4) == 0);  // sender: the node
      CHECK(load64(12) == Trade::indexService.value);
      CHECK(load64(Index::methodAt) == indexMethod.value);
      CHECK(load64(Index::emitterAt) == AccountNumber{"trade"}.value);
      CHECK(load32(Index::eventNumAt) == 0x01020304);
      CHECK(load32(Index::blockNumAt) == 0x05060708);
      const std::uint32_t at = Index::argsAt + 4 + load32(Index::valueOffAt);
      REQUIRE(at == Index::fixedEnd);
      CHECK(action[at] == 1);
      CHECK(std::vector<char>(action.begin() + at + 1, action.end()) == request);
   }
   // The keys put the newest first
   const auto key = [](const Key& k) { return std::string(reinterpret_cast<const char*>(k.b), k.n); };
   CHECK(key(Index::tradesKey(3, 10, 0)) < key(Index::tradesKey(3, 9, 5)));
   CHECK(key(Index::tradesKey(3, 10, 5)) < key(Index::tradesKey(3, 10, 4)));
   CHECK(key(Index::tradesKey(3, 1, 0)) < key(Index::tradesKey(4, 100, 0)));
   CHECK(key(Index::historyKey(7, 3, 10, 5)) < key(Index::historyKey(7, 3, 10, 4)));
   CHECK(key(Index::historyKey(7, 3, 1, 0)) < key(Index::historyKey(7, 4, 9, 0)));
   CHECK(Index::historyKey(7, 3, 10, 5).n == 21);
   CHECK(Index::tradesKey(3, 10, 5).n == 13);
}
