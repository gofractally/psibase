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
#include <services/user/TradeCandles.hpp>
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

      const BlockTime when{MicroSeconds{0x1112131415161718ll}};
      const IndexArgs args{AccountNumber{"trade"}, {}, request, 0x01020304, Index::gas, 0x05060708, when};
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
      CHECK(load64(Index::blockTimeAt) == 0x1112131415161718ull);
      const std::uint32_t at = Index::argsAt + 4 + load32(Index::valueOffAt);
      REQUIRE(at == Index::fixedEnd);
      CHECK(action[at] == 1);
      CHECK(std::vector<char>(action.begin() + at + 1, action.end()) == request);
      if (traded)
      {
         // ... and in the request, the two amounts a candle is made of
         const std::uint32_t record = at + 1 + Wire::activitySize;
         CHECK(load64(record + Wire::tradedBaseAt) == t.base);
         CHECK(load64(record + Wire::tradedQuoteAt) == t.quote);
      }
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

// ── candles (amendment 11) ────────────────────────────────────────────────

namespace
{
   using u64 = std::uint64_t;
   using u32 = std::uint32_t;
   constexpr u64 most = ~u64{0};

   bool same(const CandleRec& a, const CandleRec& b)
   {
      return a.start == b.start && a.openQuote == b.openQuote && a.openBase == b.openBase &&
             a.highQuote == b.highQuote && a.highBase == b.highBase && a.lowQuote == b.lowQuote &&
             a.lowBase == b.lowBase && a.closeQuote == b.closeQuote && a.closeBase == b.closeBase &&
             a.volumeBase == b.volumeBase && a.volumeQuote == b.volumeQuote && a.trades == b.trades;
   }
   /// A candle of these trades, (base, quote) each, in this order
   CandleRec of(std::initializer_list<std::pair<u64, u64>> trades)
   {
      CandleRec c;
      bool      first = true;
      for (auto [base, quote] : trades)
      {
         if (first)
            c = Candles::opened(7'200, base, quote);
         else
            Candles::fold(c, base, quote);
         first = false;
      }
      return c;
   }
}  // namespace

TEST_CASE("wire: a candle's row is the platform's packing of its record", "[wire][candles]")
{
   const CandleRec c{0x01020304,
                     0x1112131415161718ull,
                     0x2122232425262728ull,
                     0x3132333435363738ull,
                     0x4142434445464748ull,
                     0x5152535455565758ull,
                     0x6162636465666768ull,
                     0x7172737475767778ull,
                     0x8182838485868788ull,
                     0x9192939495969798ull,
                     0xa1a2a3a4a5a6a7a8ull,
                     0xb1b2b3b4};
   char       buf[Wire::candleSize];
   const auto packed = psio::to_pssz(Candle{c.start, c.openQuote, c.openBase, c.highQuote, c.highBase,
                                            c.lowQuote, c.lowBase, c.closeQuote, c.closeBase,
                                            c.volumeBase, c.volumeQuote, c.trades});
   CHECK(upTo(buf, Wire::candle(buf, c)) == packed);
   REQUIRE(packed.size() == Wire::candleSize);
   CandleRec back;
   REQUIRE(Wire::readCandle(packed.data(), static_cast<u32>(packed.size()), back));
   CHECK(same(back, c));
   // What is not a candle's row is not read as one
   CHECK(!Wire::readCandle(packed.data(), Wire::candleSize - 1, back));
   CHECK(!Wire::readCandle(packed.data(), Wire::candleSize + 1, back));
   auto other = packed;
   other[0]   = static_cast<char>(Wire::candleSize);
   CHECK(!Wire::readCandle(other.data(), Wire::candleSize, back));

   // The rows of a market's series lie the newest first, a series after
   // another, a market after another
   const auto key = [](const Key& k) { return std::string(reinterpret_cast<const char*>(k.b), k.n); };
   CHECK(Index::candleKey(3, 0, 60).n == 10);
   CHECK(Index::candlesPrefix(3, 0).n == 6);
   CHECK(key(Index::candleKey(3, 0, 120)) < key(Index::candleKey(3, 0, 60)));
   CHECK(key(Index::candleKey(3, 0, ~u32{0})) < key(Index::candleKey(3, 0, 0xffffff00)));
   CHECK(key(Index::candleKey(3, 0, 0)) < key(Index::candleKey(3, 1, ~u32{0})));
   CHECK(key(Index::candleKey(3, 3, 0)) < key(Index::candleKey(4, 0, ~u32{0})));
   CHECK(key(Index::candleKey(3, 2, 7'200)).starts_with(key(Index::candlesPrefix(3, 2))));
   // ... and are no row of the trades or of anybody's history
   CHECK(key(Index::candlesPrefix(0, 0))[0] != key(Index::tradesKey(0, 0, 0))[0]);
   CHECK(key(Index::candlesPrefix(0, 0))[0] != key(Index::historyKey(0, 0, 0, 0))[0]);
}

TEST_CASE("wire: the four series, and where a candle begins", "[wire][candles]")
{
   CHECK(Candles::seriesOf(60) == 0);
   CHECK(Candles::seriesOf(300) == 1);
   CHECK(Candles::seriesOf(3'600) == 2);
   CHECK(Candles::seriesOf(86'400) == 3);
   for (u32 other : {u32{0}, u32{1}, u32{59}, u32{61}, u32{120}, u32{299}, u32{301}, u32{3'599}, u32{3'601},
                     u32{86'399}, u32{86'401}, u32{604'800}, ~u32{0}})
      CHECK(Candles::seriesOf(other) == Candles::series);

   // A block's time is in microseconds; a candle begins at a whole number
   // of its intervals, in seconds
   const std::int64_t s = 1'000'000;
   CHECK(Candles::startOf(0, 60) == 0);
   CHECK(Candles::startOf(59 * s + 999'999, 60) == 0);
   CHECK(Candles::startOf(60 * s, 60) == 60);
   CHECK(Candles::startOf(60 * s + 1, 60) == 60);
   CHECK(Candles::startOf(119 * s + 999'999, 60) == 60);
   // the last microsecond of a day, and the first of the next
   const std::int64_t day = 20'434 * std::int64_t{86'400};  // 2025-12-12
   CHECK(Candles::startOf((day + 86'399) * s + 999'999, 60) == day + 86'340);
   CHECK(Candles::startOf((day + 86'399) * s + 999'999, 300) == day + 86'100);
   CHECK(Candles::startOf((day + 86'399) * s + 999'999, 3'600) == day + 82'800);
   CHECK(Candles::startOf((day + 86'399) * s + 999'999, 86'400) == day);
   for (u32 interval : Candles::intervals)
      CHECK(Candles::startOf((day + 86'400) * s, interval) == day + 86'400);
   // as far as the seconds of a u32 go
   CHECK(Candles::startOf(std::int64_t{0xffffffff} * s + 999'999, 60) == 4'294'967'280u);
   CHECK(Candles::startOf(std::int64_t{0xffffffff} * s + 999'999, 86'400) == 4'294'944'000u);
   // (no block is of a time before 1970)
   CHECK(Candles::startOf(-1, 60) == 0);
}

TEST_CASE("wire: how a trade enters a candle", "[wire][candles]")
{
   // The first trade is all four prices
   CHECK(same(of({{100, 200}}), CandleRec{7'200, 200, 100, 200, 100, 200, 100, 200, 100, 100, 200, 1}));
   // Open stays, close moves; a price above is the high, a price below the low
   CHECK(same(of({{100, 200}, {10, 30}, {10, 10}, {4, 10}}),
              CandleRec{7'200, 200, 100, 30, 10, 10, 10, 10, 4, 124, 250, 4}));
   // On equal prices the earlier trade keeps the high and the low, though
   // its amounts are other amounts
   CHECK(same(of({{100, 200}, {1, 2}, {50, 100}}),
              CandleRec{7'200, 200, 100, 200, 100, 200, 100, 100, 50, 151, 302, 3}));
   CHECK(same(of({{3, 9}, {7, 7}, {2, 6}, {5, 5}, {1, 2}}), CandleRec{7'200, 9, 3, 9, 3, 7, 7, 2, 1, 18, 29, 5}));

   // Prices a product of 64 bits would compare wrongly: 2^63 / 1 against
   // 1 / 2, where the low 64 bits of 2^63 * 2 are nothing
   {
      const u64 big = u64{1} << 63;
      CHECK(Candles::above(big, 1, 1, 2));
      CHECK(!Candles::above(1, 2, big, 1));
      CHECK(big * 2 < u64{1} * 1);  // (what the low 64 bits of the products say)
      CHECK(same(of({{2, 1}, {1, big}}), CandleRec{7'200, 1, 2, big, 1, 1, 2, big, 1, 3, big + 1, 2}));
      CHECK(same(of({{1, big}, {2, 1}}), CandleRec{7'200, big, 1, big, 1, 1, 2, 1, 2, 3, big + 1, 2}));
      // ... and two that differ by one part in 2^63
      CHECK(Candles::above(big + 1, 3, big, 3));
      CHECK(!Candles::above(big, 3, big + 1, 3));
      CHECK(!Candles::above(big, 3, big, 3));
      CHECK(same(of({{3, big}, {3, big + 1}, {3, big - 1}}),
                 CandleRec{7'200, big, 3, big + 1, 3, big - 1, 3, big - 1, 3, 9, most, 3}));
   }
   // Prices a division would call equal: (2^62 + 1) / 2^62 is below
   // 2^62 / (2^62 - 1) by one part in 2^124
   {
      const u64 q = u64{1} << 62;
      CHECK(static_cast<double>(q + 1) / static_cast<double>(q) ==
            static_cast<double>(q) / static_cast<double>(q - 1));
      CHECK((q + 1) / q == q / (q - 1));
      CHECK(Candles::above(q, q - 1, q + 1, q));
      CHECK(!Candles::above(q + 1, q, q, q - 1));
      const CandleRec up = of({{q, q + 1}, {q - 1, q}});
      CHECK((up.highQuote == q && up.highBase == q - 1 && up.lowQuote == q + 1 && up.lowBase == q));
      const CandleRec down = of({{q - 1, q}, {q, q + 1}});
      CHECK((down.highQuote == q && down.highBase == q - 1 && down.lowQuote == q + 1 && down.lowBase == q));
   }
   // The largest amounts there are: the products fill 128 bits
   CHECK(Candles::above(most, most - 1, most, most));
   CHECK(Candles::above(most, most, most - 1, most));
   CHECK(!Candles::above(most, most, most, most));
   CHECK(Candles::above(most, 1, most - 1, 1));
   CHECK(Candles::above(1, most - 1, 1, most));

   // The volumes hold at the most a u64 has
   CHECK(Candles::held(most - 1, 1) == most);
   CHECK(Candles::held(most - 1, 2) == most);
   CHECK(Candles::held(most, 1) == most);
   CHECK(Candles::held(most, most) == most);
   CHECK(Candles::held(1, most) == most);
   CHECK(Candles::held(0, most) == most);
   CHECK(Candles::held(most - 5, 4) == most - 1);
   {
      const CandleRec c = of({{most - 1, 5}, {1, most}, {1, 1}});
      CHECK((c.volumeBase == most && c.volumeQuote == most && c.trades == 3));
      CHECK((c.highQuote == most && c.highBase == 1 && c.lowQuote == 5 && c.lowBase == most - 1));
   }
   // ... and the count at the most a u32 has
   {
      CandleRec c = of({{100, 200}});
      c.trades    = ~u32{0} - 1;
      Candles::fold(c, 1, 3);
      CHECK(c.trades == ~u32{0});
      Candles::fold(c, 1, 1);
      CHECK(c.trades == ~u32{0});
      CHECK(same(c, CandleRec{7'200, 200, 100, 3, 1, 1, 1, 1, 1, 102, 204, ~u32{0}}));
   }
}
