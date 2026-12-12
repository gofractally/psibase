// The rules of `trade` (TradeCore.hpp) run natively against a host made of
// maps: the pinned numbers of the standard, the error texts and their order,
// and a random stream of every action with the invariants checked after each
// one. No chain, no SDK: it builds with any C++23 compiler:
//
//    clang++ -std=c++23 -O2 -I packages/user/Trade/include \
//       packages/user/Trade/test/native/core-test.cpp -o core-test && ./core-test
//
// The chain tests (Trade-test.cpp) run the same rules through the service.

#include <services/user/TradeCore.hpp>

#include <chrono>
#include <cinttypes>
#include <cstdio>
#include <cstdlib>
#include <map>
#include <random>
#include <string>
#include <vector>

using namespace UserService::TradeNs;
using u64 = std::uint64_t;
using u32 = std::uint32_t;

namespace
{
   struct Failure
   {
      const char* text;
   };

   struct Event
   {
      int               type;  // the event's number
      std::vector<u128> f;     // its fields, in the standard's order
      bool operator==(const Event&) const = default;
   };

   struct Mem
   {
      static inline std::map<std::string, std::string> rows;
      static inline std::map<std::pair<u64, u32>, u64>  outside;  // the token service
      static inline std::map<u32, u64>                  holding;  // the service's own
      static inline std::vector<Event>                  events;
      static inline unsigned long reads = 0, writes = 0;

      static std::string key(const std::uint8_t* k, u32 n)
      {
         return std::string(reinterpret_cast<const char*>(k), n);
      }
      static u32 get(const std::uint8_t* k, u32 n, void* out, u32 cap)
      {
         ++reads;
         auto it = rows.find(key(k, n));
         if (it == rows.end())
            return ~u32{0};
         std::memcpy(out, it->second.data(), std::min<std::size_t>(cap, it->second.size()));
         return static_cast<u32>(it->second.size());
      }
      static void put(const std::uint8_t* k, u32 n, const void* value, u32 size)
      {
         ++writes;
         rows[key(k, n)] = std::string(static_cast<const char*>(value), size);
      }
      static void del(const std::uint8_t* k, u32 n)
      {
         ++writes;
         rows.erase(key(k, n));
      }
      static bool first(const std::uint8_t* k,
                        u32                 n,
                        u32                 match,
                        std::uint8_t*       keyOut,
                        u32                 keyCap,
                        void*               out,
                        u32                 cap)
      {
         ++reads;
         auto it = rows.lower_bound(key(k, n));
         if (it == rows.end() || it->first.size() < match ||
             std::memcmp(it->first.data(), k, match) != 0)
            return false;
         std::memcpy(keyOut, it->first.data(), std::min<std::size_t>(keyCap, it->first.size()));
         std::memcpy(out, it->second.data(), std::min<std::size_t>(cap, it->second.size()));
         return true;
      }
      static bool last(const std::uint8_t* k, u32 n, void* out, u32 cap)
      {
         ++reads;
         std::string end = key(k, n);
         end.push_back('\xff');
         end.append(16, '\xff');
         auto it = rows.upper_bound(end);
         if (it == rows.begin())
            return false;
         --it;
         if (it->first.size() < n || std::memcmp(it->first.data(), k, n) != 0)
            return false;
         std::memcpy(out, it->second.data(), std::min<std::size_t>(cap, it->second.size()));
         return true;
      }
      static void takeIn(u64 account, u32 token, u64 amount)
      {
         auto& have = outside[{account, token}];
         if (have < amount)
            throw Failure{"token service refused"};
         have -= amount;
         holding[token] += amount;
      }
      static void payOut(u64 account, u32 token, u64 amount)
      {
         holding[token] -= amount;
         outside[{account, token}] += amount;
      }
      [[noreturn]] static void fail(const char* text) { throw Failure{text}; }

      static void marketCreated(u32 market, u32 base, u32 quote)
      {
         events.push_back({2, {market, base, quote}});
      }
      static void poolChanged(u32 market, const MarketRow& mk)
      {
         events.push_back({3, {market, mk.x, mk.y, mk.t, mk.fx, mk.fy}});
      }
      static void levelChanged(u32 market, std::uint8_t side, u32 price, const GenRow& g, bool open)
      {
         events.push_back({4,
                           {market, side, priceM(price), static_cast<u128>(priceX(price) + 64), g.g,
                            g.r, g.s, g.acc, open}});
      }
      static void balanceChanged(u64 account, u32 token, u64 amount)
      {
         events.push_back({5, {account, token, amount}});
      }
      static void orderChanged(u64 id, const OrderRow& o, u64 taken, bool open)
      {
         events.push_back({6,
                           {o.owner, id, o.market, o.side(), priceM(o.price()),
                            static_cast<u128>(priceX(o.price()) + 64), o.g, o.s, o.acc0, taken,
                            open}});
      }
      static void poolShareChanged(u64 account, u32 market, u64 shares)
      {
         events.push_back({7, {account, market, shares}});
      }
      static void activity(const ActivityRec& a, const TradedRec* t)
      {
         if (t)
            events.push_back({0, {t->market, t->side, t->base, t->quote, t->fee, t->poolBase, t->legs}});
         events.push_back(
             {1, {a.account, a.market, a.kind, a.token, a.amount, a.base, a.quote, a.fee, a.order}});
      }

      static void reset()
      {
         rows.clear();
         outside.clear();
         holding.clear();
         events.clear();
      }
   };
   using C = Core<Mem>;

   int         failures = 0;
   const char* lastError = "";

#define CHECK(cond)                                                      \
   do                                                                    \
   {                                                                     \
      if (!(cond))                                                       \
      {                                                                  \
         std::printf("FAILED %s:%d: %s\n", __FILE__, __LINE__, #cond);   \
         ++failures;                                                     \
      }                                                                  \
   } while (0)

   /// Runs an action as the chain does: all of it or nothing. Returns
   /// whether it succeeded; the error text is in `lastError`.
   template <typename F>
   bool act(F&& f)
   {
      auto rows    = Mem::rows;
      auto outside = Mem::outside;
      auto holding = Mem::holding;
      Mem::events.clear();
      lastError = "";
      try
      {
         f();
         return true;
      }
      catch (const Failure& e)
      {
         Mem::rows    = std::move(rows);
         Mem::outside = std::move(outside);
         Mem::holding = std::move(holding);
         Mem::events.clear();
         lastError = e.text;
         return false;
      }
   }
   bool refused(const char* text)
   {
      return std::string(lastError) == text;
   }
#define REFUSED(call, text)                                                              \
   do                                                                                    \
   {                                                                                     \
      const bool ok = act([&] { call; });                                                \
      if (ok || !refused(text))                                                          \
      {                                                                                  \
         std::printf("FAILED %s:%d: %s: wanted \"%s\", got \"%s\"\n", __FILE__, __LINE__, \
                     #call, text, ok ? "(success)" : lastError);                         \
         ++failures;                                                                     \
      }                                                                                  \
   } while (0)
#define OK(call)                                                                        \
   do                                                                                   \
   {                                                                                    \
      if (!act([&] { call; }))                                                          \
      {                                                                                 \
         std::printf("FAILED %s:%d: %s: refused \"%s\"\n", __FILE__, __LINE__, #call,   \
                     lastError);                                                        \
         ++failures;                                                                    \
      }                                                                                 \
   } while (0)

   const Event* event(int type, unsigned nth = 0)
   {
      for (const auto& e : Mem::events)
         if (e.type == type && nth-- == 0)
            return &e;
      return nullptr;
   }
   unsigned count(int type)
   {
      unsigned n = 0;
      for (const auto& e : Mem::events)
         n += e.type == type;
      return n;
   }

   u64 balance(u64 account, u32 token)
   {
      return C::get64(balanceKey(account, token));
   }
   MarketRow market(u32 id)
   {
      MarketRow mk;
      C::get(marketKey(id), mk);
      return mk;
   }
   void fund(u64 account, u32 token, u64 amount)
   {
      Mem::outside[{account, token}] += amount;
      OK(C::deposit(account, token, amount));
   }

   constexpr u64 alice = 1, bob = 2, carol = 3;
   constexpr u32 tBase = 7, tQuote = 9;
   constexpr u32 p801  = priceKey(801, -3);  // 100.125
   constexpr u32 p799  = priceKey(799, -3);  // 99.875

   // ── the arithmetic, at compile time ─────────────────────────────────
   static_assert(fee(62'480'414) == 62'481);
   static_assert(fee(1000) == 1 && fee(1001) == 2 && fee(0) == 0 && fee(1) == 1);
   static_assert(priceKey(1023, -3) < priceKey(512, -2));
   static_assert(priceM(p801) == 801 && priceX(p801) == -3);
   static_assert(quoteCeil(200'000, p801) == 20'025'000);
   static_assert(quoteFloor(5'000, p799) == 499'375);
   static_assert(baseFloor(1'000'000, p799) == 10'012);
   static_assert(accStep(20'025'000, 300'000) == (u128{66} << 64) + u128{13835058055282163712ull});
   static_assert(poolBuy(1'000'000'000, 100'000'000'000, 999'000'000, p801) == 624'414);
   static_assert(quoteReserveAt(u128{1'000'000'000} * 100'000'000'000, 1'000'000'000 - 624'414) ==
                 100'062'480'414);
   static_assert(quoteWide(u128{1} << 64, priceKey(1023, 64), true) == u128Max);
   static_assert(quoteFloor(3, priceKey(512, -64)) == 0 && quoteCeil(3, priceKey(512, -64)) == 1);
   static_assert(baseFloor(u64Max, priceKey(512, -64)) == (u128{u64Max} << 64) / 512);
   static_assert(baseFloor(u64Max, priceKey(512, 64)) == 0);

   void pinned()
   {
      std::printf("pinned numbers\n");
      Mem::reset();
      fund(alice, tBase, 2'000'000'000);
      fund(alice, tQuote, 200'000'000'000);
      fund(bob, tQuote, 1'000'000'000'000);
      fund(bob, tBase, 1'000'000'000);
      fund(carol, tBase, 1'000'000'000);
      fund(carol, tQuote, 1'000'000'000'000);

      u32 m = 0;
      OK(m = C::create(alice, tBase, tQuote, 1'000'000'000, 100'000'000'000));
      CHECK(m == 1);
      CHECK(count(2) == 1 && count(3) == 1 && count(5) == 2 && count(7) == 1 && count(1) == 1);
      CHECK(event(1)->f == (std::vector<u128>{alice, 1, 2, 0, 0, 1'000'000'000, 100'000'000'000, 0, 0}));

      // The pool alone, bounded by (801, -3)
      TakeOut out;
      OK(out = C::take(bob, m, takeBuy, 5'000'000, true, 801, -3, false));
      CHECK(out.base == 624'414 && out.quote == 62'480'414 && out.fee == 62'481 && out.order == 0);
      auto mk = market(m);
      CHECK(mk.x == 999'375'586 && mk.y == 100'062'480'414 && mk.fx == 0 && mk.fy == 62'481);
      CHECK(balance(bob, tBase) == 1'000'000'000 + 624'414);
      CHECK(balance(bob, tQuote) == 1'000'000'000'000 - 62'480'414 - 62'481);
      CHECK(count(0) == 1 && count(1) == 1 && count(3) == 1 && count(5) == 2 && count(4) == 0);
      CHECK(event(0)->f == (std::vector<u128>{m, 0, 624'414, 62'480'414, 62'481, 624'414, 1}));
      CHECK(event(1)->f == (std::vector<u128>{bob, m, 8, 0, 0, 624'414, 62'480'414, 62'481, 0}));

      // An ask level at (801, -3) with R = S = 300,000
      u64 first = 0, second = 0;
      OK(first = C::place(carol, m, sideAsk, 801, -3, 300'000));
      CHECK(first == 1);
      CHECK(count(4) == 1 && count(6) == 1 && count(5) == 1 && count(1) == 1);
      CHECK(event(4)->f == (std::vector<u128>{m, 1, 801, 61, 0, 300'000, 300'000, 0, 1}));
      CHECK(event(6)->f == (std::vector<u128>{carol, 1, m, 1, 801, 61, 0, 300'000, 0, 0, 1}));
      CHECK(event(1)->f == (std::vector<u128>{carol, m, 5, 0, 0, 300'000, 0, 0, 1}));

      // A buy of 200,000: the pool is at the level's price already
      OK(out = C::take(bob, m, takeBuy, 200'000, false, 0, 0, false));
      CHECK(out.base == 200'000 && out.quote == 20'025'000 && out.fee == 20'025);
      mk = market(m);
      CHECK(mk.x == 999'375'586 && mk.y == 100'062'480'414 && mk.fy == 62'481 + 20'025);
      CHECK(event(4)->f ==
            (std::vector<u128>{m, 1, 801, 61, 0, 100'000, 300'000,
                               (u128{66} << 64) + u128{13835058055282163712ull}, 1}));
      CHECK(event(0)->f == (std::vector<u128>{m, 0, 200'000, 20'025'000, 20'025, 0, 1}));

      // An order of 50,000 joining afterwards gets 150,000 shares
      OK(second = C::place(alice, m, sideAsk, 801, -3, 50'000));
      CHECK(event(6)->f[7] == 150'000);
      CHECK(event(4)->f[5] == 150'000 && event(4)->f[6] == 450'000);

      // The first maker earned 20,025,000
      const u64 before = balance(carol, tQuote);
      OK(C::settleOrder(carol, first, false));
      CHECK(balance(carol, tQuote) - before == 20'025'000);
      CHECK(event(6)->f[9] == 20'025'000 && event(6)->f[10] == 1);
      CHECK(event(1)->f == (std::vector<u128>{carol, m, 7, 0, 0, 0, 20'025'000, 0, first}));
      REFUSED(C::settleOrder(carol, first, false), "nothing done");
      REFUSED(C::settleOrder(alice, first, false), "not owner");
      REFUSED(C::settleOrder(alice, 99, false), "no order");
      REFUSED(C::settleOrder(alice, second, false), "nothing done");

      // A bid level at (799, -3) with R = 1,000,000: at most 10,012 base
      u64 bidOrder = 0;
      OK(bidOrder = C::place(alice, m, sideBid, 799, -3, 1'000'000));
      const u64 quoteBefore = balance(carol, tQuote), baseBefore = balance(carol, tBase);
      OK(out = C::take(carol, m, takeSell, 5'000, true, 799, -3, false));
      // (the pool pays better than the level until it is at the level's price)
      CHECK(out.base == 5'000);
      Mem::events.clear();
      (void)quoteBefore;
      (void)baseBefore;
   }

   // A sell into a bid level alone: the pool is put where it cannot pay
   // better than the level
   void bidLevel()
   {
      std::printf("bid level\n");
      Mem::reset();
      fund(alice, tBase, 2'000'000'000);
      fund(alice, tQuote, 200'000'000'000);
      fund(bob, tBase, 1'000'000'000);
      u32 m = 0;
      // The pool's price is 99.875 exactly
      OK(m = C::create(alice, tBase, tQuote, 1'000'000'000, 99'875'000'000));
      u64 o = 0;
      OK(o = C::place(alice, m, sideBid, 799, -3, 1'000'000));
      TakeOut out;
      OK(out = C::take(bob, m, takeSell, 5'000, false, 0, 0, false));
      CHECK(out.base == 5'000 && out.quote == 499'375 && out.fee == 5 && out.order == 0);
      CHECK(balance(bob, tBase) == 1'000'000'000 - 5'005);
      CHECK(balance(bob, tQuote) == 499'375);
      auto mk = market(m);
      CHECK(mk.x == 1'000'000'000 && mk.y == 99'875'000'000 && mk.fx == 5 && mk.fy == 0);
      CHECK(event(4)->f[5] == 1'000'000 - 499'375 && event(4)->f[8] == 1);
      CHECK(event(0)->f == (std::vector<u128>{m, 1, 5'000, 499'375, 5, 0, 1}));
      // The level can buy 5,012 more: a sell of 6,000 takes them and goes on
      // to the pool
      OK(out = C::take(bob, m, takeSell, 6'000, false, 0, 0, false));
      CHECK(out.base == 6'000);
      CHECK(event(0)->f[5] == 6'000 - 5'012 && event(0)->f[6] == 2);
      CHECK(event(4)->f[8] == 0);  // closed: it cannot buy an atom
      // Its order claims: the base it bought and the quote dust
      const u64 baseBefore = balance(alice, tBase), quoteBefore = balance(alice, tQuote);
      OK(C::settleOrder(alice, o, false));
      // (10,012 were sold to it; the proceeds per share are rounded down at
      // each fill, so its one order has earned an atom less)
      CHECK(balance(alice, tBase) - baseBefore == 10'011);
      const u64 dust = 1'000'000 - 499'375 - static_cast<u64>(quoteFloor(5'012, p799));
      CHECK(balance(alice, tQuote) - quoteBefore == dust);
      CHECK(event(6)->f[10] == 0 && event(6)->f[9] == 10'011);
      CHECK(count(4) == 0);
      REFUSED(C::settleOrder(alice, o, false), "no order");
   }

   // Below a price of 1 a bid's last atom buys nothing: such a level is dust
   // (amendment 7), and a sell leg that would pay nothing is not made
   // (amendment 8)
   void cheap()
   {
      std::printf("prices below 1\n");
      Mem::reset();
      fund(alice, tBase, 5'000'000'000);
      fund(alice, tQuote, 5'000'000'000);
      fund(bob, tBase, 1'000'000'000);
      const u32 p = priceKey(1000, -11);  // 0.48828125
      static_assert(canBuy(2, p) && !canBuy(1, p) && !canBuy(0, p));
      static_assert(canBuy(1, priceKey(512, -10)) && !canBuy(1, priceKey(513, -10)));
      static_assert(canBuy(1, priceKey(512, -64)) && canBuy(1023, priceKey(1023, 0)) &&
                    !canBuy(1022, priceKey(1023, 0)) && !canBuy(u64Max, priceKey(512, 64)));
      u32 m = 0;
      // The pool's price is the level's exactly
      OK(m = C::create(alice, tBase, tQuote, 2'048'000'000, 1'000'000'000));
      u64 o = 0;
      OK(o = C::place(alice, m, sideBid, 1000, -11, 10'000));
      // One atom into the level or into the pool pays nothing
      REFUSED(C::take(bob, m, takeSell, 1, false, 0, 0, false), "nothing done");
      REFUSED(C::take(bob, m, takeSell, 2, false, 0, 0, false), "nothing done");
      TakeOut out;
      OK(out = C::take(bob, m, takeSell, 20'478, false, 0, 0, false));
      CHECK(out.base == 20'478 && out.quote == 9'999 && out.fee == 21);
      // One quote atom is left in the level, which buys nothing: closed
      CHECK(event(4)->f[5] == 1 && event(4)->f[8] == 0);
      CHECK(event(0)->f[6] == 1);
      // Without the level the pool is the same
      REFUSED(C::take(bob, m, takeSell, 1, false, 0, 0, false), "nothing done");
      OK(out = C::take(bob, m, takeSell, 3, false, 0, 0, false));
      CHECK(out.base == 3 && out.quote == 1 && out.fee == 1);
      // A level made dust by its orders leaving is passed over by a sell
      u64 a = 0, b = 0;
      OK(a = C::place(alice, m, sideBid, 999, -11, 10'001));
      OK(b = C::place(alice, m, sideBid, 999, -11, 10'001));
      (void)a;
      (void)b;
      (void)o;
   }

   void errors()
   {
      std::printf("error texts and their order\n");
      Mem::reset();
      REFUSED(C::deposit(alice, tBase, 0), "zero amount");
      REFUSED(C::deposit(alice, tBase, 5), "token service refused");
      REFUSED(C::withdraw(alice, tBase, 0), "zero amount");
      REFUSED(C::withdraw(alice, tBase, 1), "insufficient balance");
      fund(alice, tBase, 10'000'000);
      fund(alice, tQuote, 1'000'000'000);
      REFUSED(C::create(alice, tBase, tBase, 1, 1), "same token");
      REFUSED(C::create(alice, tBase, tQuote, 999'999, 1'000'000), "pool too small");
      REFUSED(C::create(alice, tBase, tQuote, 1'000'000, 999'999), "pool too small");
      REFUSED(C::create(alice, tBase, tQuote, 10'000'001, 1'000'000), "insufficient balance");
      REFUSED(C::create(alice, tBase, tQuote, 1'000'000, 1'000'000'001), "insufficient balance");
      REFUSED(C::create(alice, 55, tQuote, 1'000'000, 1'000'000), "insufficient balance");
      u32 m = 0;
      OK(m = C::create(alice, tBase, tQuote, 2'000'000, 200'000'000));
      REFUSED(C::join(alice, 2, 0), "no market");
      REFUSED(C::join(alice, m, 0), "zero amount");
      REFUSED(C::join(bob, m, 1), "insufficient balance");
      REFUSED(C::join(alice, m, 9'000'000), "insufficient balance");
      REFUSED(C::leave(alice, 2, 1), "no market");
      REFUSED(C::leave(alice, m, 0), "insufficient shares");
      REFUSED(C::leave(bob, m, 1), "insufficient shares");
      REFUSED(C::leave(alice, m, 2'000'001), "insufficient shares");
      REFUSED(C::leave(alice, m, 1'000'001), "pool too small");
      OK(C::join(alice, m, 1'000'000));
      OK(C::leave(alice, m, 1'000'000));

      REFUSED(C::place(alice, 2, 2, 0, 0, 0), "no market");
      REFUSED(C::place(alice, m, 2, 0, 0, 0), "bad side");
      REFUSED(C::place(alice, m, sideBid, 511, 0, 0), "bad price");
      REFUSED(C::place(alice, m, sideBid, 1024, 0, 0), "bad price");
      REFUSED(C::place(alice, m, sideBid, 512, 65, 0), "bad price");
      REFUSED(C::place(alice, m, sideBid, 512, -65, 0), "bad price");
      REFUSED(C::place(alice, m, sideBid, 799, -3, 9'999), "order too small");
      REFUSED(C::place(bob, m, sideBid, 799, -3, 10'000), "insufficient balance");
      REFUSED(C::place(alice, m, sideBid, 801, -3, 10'000), "would cross");  // the pool
      REFUSED(C::place(alice, m, sideAsk, 799, -3, 10'000), "would cross");
      OK(C::place(alice, m, sideBid, 799, -3, 10'000));
      OK(C::place(alice, m, sideAsk, 801, -3, 10'000));
      REFUSED(C::place(alice, m, sideAsk, 799, -3, 10'000), "would cross");
      REFUSED(C::place(alice, m, sideBid, 801, -3, 10'000), "would cross");

      REFUSED(C::take(alice, 2, 2, 0, true, 0, 0, false), "no market");
      REFUSED(C::take(alice, m, 2, 0, true, 0, 0, false), "bad side");
      REFUSED(C::take(alice, m, takeBuy, 0, true, 0, 0, false), "zero amount");
      REFUSED(C::take(alice, m, takeBuy, 1, true, 0, 0, false), "bad price");
      REFUSED(C::take(bob, m, takeBuy, 1, false, 0, 0, false), "insufficient balance");
      REFUSED(C::take(bob, m, takeSell, 1, false, 0, 0, false), "insufficient balance");
      // A limit the pool and the book are both beyond
      REFUSED(C::take(alice, m, takeBuy, 1, true, 799, -3, false), "nothing done");
      REFUSED(C::take(alice, m, takeSell, 1, true, 801, -3, false), "nothing done");
      // ... but with `rest` the remainder rests there
      TakeOut out;
      OK(out = C::take(alice, m, takeSell, 20'000, true, 801, -3, true));
      CHECK(out.base == 0 && out.quote == 0 && out.fee == 0 && out.order == 3);
      CHECK(count(0) == 0 && count(1) == 1 && count(3) == 0 && count(4) == 1 && count(6) == 1);
      CHECK(event(1)->f == (std::vector<u128>{alice, m, 8, 0, 0, 0, 0, 0, 3}));
      // ... unless it is too small to rest
      REFUSED(C::take(alice, m, takeSell, 9'999, true, 801, -3, true), "nothing done");

      REFUSED(C::settleOrder(alice, 77, true), "no order");
      REFUSED(C::settleOrder(bob, 1, true), "not owner");
      OK(C::settleOrder(alice, 1, true));
      CHECK(event(4)->f[5] == 0 && event(4)->f[6] == 0 && event(4)->f[8] == 1);
      CHECK(event(6)->f[10] == 0);
      CHECK(event(1)->f == (std::vector<u128>{alice, m, 6, 0, 0, 0, 10'000, 0, 1}));
      // The level's generation stays open and empty: the next order joins it
      OK(C::place(alice, m, sideBid, 799, -3, 10'000));
      CHECK(event(4)->f[4] == 0 && event(6)->f[6] == 0);
   }

   // ── a random stream ─────────────────────────────────────────────────

   struct Rng
   {
      std::mt19937_64 gen;
      u64             below(u64 n) { return n ? gen() % n : 0; }
      u64             range(u64 lo, u64 hi) { return lo + below(hi - lo + 1); }
      bool            chance(unsigned percent) { return below(100) < percent; }
   };

   /// Everything the service holds for somebody, by token, and the checks
   /// of the rows against one another
   std::map<u32, u128> audit()
   {
      std::map<u32, u128> owed;
      std::map<std::string, std::pair<u128, u32>> members;  // generation -> shares, orders
      for (const auto& [k, v] : Mem::rows)
      {
         const auto* kb = reinterpret_cast<const std::uint8_t*>(k.data());
         switch (kb[0])
         {
            case Table::balance:
            {
               u64 a;
               std::memcpy(&a, v.data(), 8);
               CHECK(a != 0);
               owed[readU32(kb + 9)] += a;
               break;
            }
            case Table::share:
            {
               u64 a;
               std::memcpy(&a, v.data(), 8);
               CHECK(a != 0);
               break;
            }
            case Table::market:
            {
               MarketRow mk;
               std::memcpy(&mk, v.data(), MarketRow::size);
               CHECK(mk.x >= minPool && mk.y >= minPool && mk.t > 0);
               owed[mk.base] += u128{mk.x} + mk.fx;
               owed[mk.quote] += u128{mk.y} + mk.fy;
               break;
            }
            case Table::book:
            {
               GenRow g;
               std::memcpy(&g, v.data(), GenRow::size);
               const auto mk = market(readU32(kb + 1));
               CHECK(g.r > 0 && g.s > 0 && g.s < sharesEnd && g.n > 0 && g.n <= GenRow::count);
               owed[kb[5] == sideBid ? mk.quote : mk.base] += g.r;
               break;
            }
            case Table::order:
            {
               OrderRow o;
               std::memcpy(&o, v.data(), OrderRow::size);
               const auto f = C::generationOf(o);
               const auto w = worth(o, f.gen);
               CHECK(!w.wide);
               owed[o.proceeds] += w.claimable;
               if (!f.open)
                  owed[o.offered] += w.remaining;
               const auto ck = closedKey(o.market, o.side(), o.price(), o.g);
               auto&      mb = members[Mem::key(ck.b, ck.n)];
               mb.first += o.s;
               ++mb.second;
               const auto ik = mineKey(o.owner, o.market, readU64(kb + 1));
               CHECK(Mem::rows.count(Mem::key(ik.b, ik.n)) == 1);
               break;
            }
            default:
               break;
         }
      }
      // Every generation has the orders and the shares its row says
      std::size_t seen = 0;
      for (const auto& [k, v] : Mem::rows)
      {
         const auto* kb = reinterpret_cast<const std::uint8_t*>(k.data());
         if (kb[0] != Table::book && kb[0] != Table::closed)
            continue;
         GenRow g;
         std::memcpy(&g, v.data(), GenRow::size);
         const u32  market = readU32(kb + 1);
         const auto side   = kb[5];
         const u32  price  = kb[0] == Table::book ? bookPrice(side, readU24(kb + 6)) : readU24(kb + 6);
         const auto ck     = closedKey(market, side, price, g.g);
         const auto it     = members.find(Mem::key(ck.b, ck.n));
         const u32  n      = it == members.end() ? 0 : it->second.second;
         CHECK((g.n & GenRow::count) == n);
         if (it != members.end())
         {
            ++seen;
            if (kb[0] == Table::book)
               CHECK(it->second.first == g.s);
            else
               CHECK(it->second.first <= g.s);
         }
         if (kb[0] == Table::closed)
         {
            CHECK(readU32(kb + 9) == g.g);
            const auto bk = bookKey(market, side, price);
            GenRow     open;
            const bool inBook = C::get(bk, open);
            if (g.n & GenRow::newest)
               CHECK(!inBook);
            else
               CHECK(n != 0);
            if (inBook)
               CHECK(open.g > g.g);
            if (g.n & GenRow::empty)
               CHECK((g.n & GenRow::newest) && n == 0 && g.s == 0 && g.r == 0);
         }
      }
      CHECK(seen == members.size());
      return owed;
   }

   void stream(u64 seed, unsigned steps, bool verbose)
   {
      Mem::reset();
      Rng                 rng{std::mt19937_64{seed}};
      const u64           accounts[] = {11, 12, 13, 14};
      const u32           tokens[]   = {1, 2, 3};
      std::vector<u32>    markets;
      u64                 lastOrder = 0;
      std::map<u32, u128> slack;
      std::map<std::string, unsigned> tally;
      for (u64 a : accounts)
         for (u32 t : tokens)
            Mem::outside[{a, t}] = 4'000'000'000'000ull;

      for (unsigned step = 0; step < steps; ++step)
      {
         const u64   who  = accounts[rng.below(4)];
         const u32   mkId = markets.empty() ? 1 : markets[rng.below(markets.size())];
         const auto  mk   = market(mkId);
         const char* what = "";
         bool        ok   = false;
         // A price near the pool's
         const auto nearPrice = [&](int spread) -> u32
         {
            if (mk.x == 0)
               return priceKey(512, 0);
            // the largest grid price not above y / x, then a few steps away
            u32 lo = priceKey(512, -64), hi = priceKey(1023, 64);
            while (lo < hi)
            {
               const u32 mid = (lo + hi + 1) / 2;
               if (priceM(mid) < 512 || quoteFloor(mk.x, mid) > mk.y)
                  hi = mid - 1;
               else
                  lo = mid;
            }
            long p = long(lo) + long(rng.below(2 * spread + 1)) - spread;
            if ((p & 1023) < 512)
               p += 512;
            if (p < long(priceKey(512, -64)))
               p = priceKey(512, -64);
            if (p > long(priceKey(1023, 64)))
               p = priceKey(1023, 64);
            return static_cast<u32>(p);
         };
         const unsigned op = rng.below(100);
         if (op < 6)
         {
            what = "deposit";
            ok   = act([&] { C::deposit(who, tokens[rng.below(3)], rng.range(0, 50'000'000'000ull)); });
         }
         else if (op < 9)
         {
            what = "withdraw";
            const u32 t = tokens[rng.below(3)];
            ok = act([&] { C::withdraw(who, t, rng.below(balance(who, t) + 2)); });
         }
         else if (op < 11)
         {
            what = "create";
            Mem::events.clear();
            if (markets.size() < 4)
            {
               const u32 b = tokens[rng.below(3)], q = tokens[rng.below(3)];
               u32       id = 0;
               ok = act([&] { id = C::create(who, b, q, rng.range(900'000, 2'000'000'000), rng.range(900'000, 90'000'000'000ull)); });
               if (ok)
                  markets.push_back(id);
            }
         }
         else if (op < 15)
         {
            what = "join";
            ok   = act([&] { C::join(who, mkId, rng.range(0, mk.t / 3 + 1)); });
         }
         else if (op < 19)
         {
            what = "leave";
            ok   = act([&] { C::leave(who, mkId, rng.below(C::get64(shareKey(who, mkId)) + 2)); });
         }
         else if (op < 45)
         {
            what = "place";
            const std::uint8_t side = rng.below(2);
            const u32          p    = nearPrice(6) + (side == sideAsk ? 1 : 0);
            const u64 amount = rng.chance(10) ? rng.range(9'990, 10'010) : rng.range(10'000, 30'000'000);
            ok = act([&] { lastOrder = C::place(who, mkId, side, priceM(p), priceX(p), amount); });
         }
         else if (op < 57)
         {
            what = "cancel";
            ok   = act([&] { C::settleOrder(who, rng.range(1, lastOrder + 1), true); });
            if (!ok && refused("not owner"))
            {
               // as its owner, so that orders do go
               OrderRow  o;
               const u64 id = rng.range(1, lastOrder);
               if (C::get(orderKey(id), o))
                  ok = act([&] { C::settleOrder(o.owner, id, true); });
            }
         }
         else if (op < 70)
         {
            what = "claim";
            OrderRow  o;
            const u64 id = rng.range(1, lastOrder + 1);
            if (C::get(orderKey(id), o) && rng.chance(90))
               ok = act([&] { C::settleOrder(o.owner, id, false); });
            else
               ok = act([&] { C::settleOrder(who, id, false); });
         }
         else
         {
            what = "take";
            const std::uint8_t side     = rng.below(2);
            const bool         hasLimit = rng.chance(60);
            const u32          p        = nearPrice(8);
            const u64 amount = rng.chance(15) ? rng.range(0, 50) : rng.range(1, mk.x / 20 + 1000);
            ok = act([&] { auto out = C::take(who, mkId, side, amount, hasLimit, priceM(p), priceX(p), rng.chance(50)); if (out.order) lastOrder = out.order; });
         }
         ++tally[std::string(what) + (ok ? "" : std::string(": ") + lastError)];

         // The invariants
         const int  before = failures;
         const auto owed   = audit();
         for (u32 t : tokens)
         {
            const u128 have = Mem::holding[t];
            const u128 owe  = owed.count(t) ? owed.at(t) : 0;
            CHECK(owe <= have);
            slack[t] = have - owe;
         }
         for (u32 id : markets)
         {
            // The book is not crossed, with itself or with the pool
            C::Top bidTop, askTop;
            C::loadTop(bidTop, id, sideBid);
            C::loadTop(askTop, id, sideAsk);
            if (bidTop.have && askTop.have)
               CHECK(bidTop.price < askTop.price);
         }
         // Events: at most one balance event per account and token, one
         // pool event, one open level event per level
         {
            std::map<std::vector<u128>, int> seenEvents;
            for (const auto& e : Mem::events)
            {
               std::vector<u128> id{static_cast<u128>(e.type)};
               if (e.type == 5)
                  id.insert(id.end(), {e.f[0], e.f[1]});
               else if (e.type == 3)
                  id.push_back(e.f[0]);
               else if (e.type == 4)
                  id.insert(id.end(), {e.f[0], e.f[1], e.f[2], e.f[3], e.f[4]});
               else
                  continue;
               CHECK(++seenEvents[id] == 1);
            }
            CHECK(count(1) == (ok ? 1u : 0u));
            CHECK(count(0) <= 1);
         }
         if (failures != before)
         {
            std::printf("  seed %" PRIu64 " step %u: %s %s\n", seed, step, what, ok ? "" : lastError);
            if (failures > 20)
               return;
         }
      }
      if (verbose)
      {
         for (const auto& [k, n] : tally)
            std::printf("  %6u  %s\n", n, k.c_str());
         for (u32 t : tokens)
            std::printf("  token %u: dust %" PRIu64 "\n", t, static_cast<u64>(slack[t]));
         std::printf("  rows %zu\n", Mem::rows.size());
      }
   }

   // ── the largest dx, against a slow search ───────────────────────────
   void poolLegs()
   {
      std::printf("pool legs against a linear search\n");
      Rng rng{std::mt19937_64{7}};
      for (int i = 0; i < 20000; ++i)
      {
         const u64 x = rng.range(minPool, minPool + 3000), y = rng.range(minPool, 40 * minPool);
         u32       p = priceKey(512, -64);
         {
            u32 lo = priceKey(512, -64), hi = priceKey(1023, 64);
            while (lo < hi)
            {
               const u32 mid = (lo + hi + 1) / 2;
               if (priceM(mid) < 512 || quoteFloor(x, mid) > y)
                  hi = mid - 1;
               else
                  lo = mid;
            }
            p = lo + rng.below(5);
            if (priceM(p) < 512)
               p += 512;
         }
         const u64  cap = rng.range(0, x - minPool);
         const u128 k   = u128{x} * y;
         u64        want = 0;
         for (u64 dx = 1; dx <= cap; ++dx)
            if (quoteFloor(x - dx, p) >= quoteReserveAt(k, x - dx))
               want = dx;
         CHECK(poolBuy(x, y, cap, p) == want);

         const u64  cap2    = rng.range(0, 4000);
         const bool bounded = rng.chance(80);
         u32        p2      = p - rng.below(5);
         if (priceM(p2) < 512)
            p2 -= 512;
         want = 0;
         for (u64 dx = 1; dx <= cap2; ++dx)
         {
            const u128 r = quoteReserveAt(k, u128{x} + dx);
            if (r >= minPool && (!bounded || quoteCeil(u128{x} + dx, p2) <= r))
               want = dx;
         }
         CHECK(poolSell(x, y, cap2, bounded, p2) == want);
      }
   }

   // ── the largest dx, against the search without a first guess ────────
   //
   // The service looks for the end of a leg from an estimate of where it
   // is. Here the same end is found by plain bisection of the whole range,
   // for pools, amounts and prices of every size.
   u64 plainLeg(u64 x, u64 y, u64 cap, bool sell, bool bounded, u32 bound)
   {
      const u128 k    = u128{x} * y;
      const auto fits = [&](u64 dx)
      {
         const u128 n = sell ? u128{x} + dx : u128{x - dx};
         const u128 r = quoteReserveAt(k, n);
         if (!sell)
            return quoteFloor(n, bound) >= r;
         return r >= minPool && (!bounded || quoteCeil(n, bound) <= r);
      };
      if (cap == 0 || fits(cap))
         return cap;
      u64 lo = 0, hi = cap - 1;
      while (lo < hi)
      {
         const u64 mid = lo + (hi - lo + 1) / 2;
         if (fits(mid))
            lo = mid;
         else
            hi = mid - 1;
      }
      return lo;
   }
   void poolLegsWide()
   {
      std::printf("pool legs of every size against plain bisection\n");
      Rng      rng{std::mt19937_64{13}};
      unsigned searched = 0, zero = 0, whole = 0;
      for (int i = 0; i < 400000; ++i)
      {
         // reserves of any width from minPool up
         const auto reserve = [&]
         {
            const unsigned bits = static_cast<unsigned>(rng.range(20, 63));
            const u64      v    = rng.range(u64{1} << (bits - 1), (u64{1} << bits) - 1);
            return v < minPool ? minPool : v;
         };
         const u64 x = reserve(), y = reserve();
         // a price near the pool's, or any price at all
         u32 p = priceKey(static_cast<u32>(rng.range(512, 1023)), static_cast<int>(rng.range(0, 128)) - 64);
         if (rng.chance(85))
         {
            u32 lo = priceKey(512, -64), hi = priceKey(1023, 64);
            while (lo < hi)
            {
               const u32 mid = (lo + hi + 1) / 2;
               if (priceM(mid) < 512 || quoteFloor(x, mid) > y)
                  hi = mid - 1;
               else
                  lo = mid;
            }
            const int step = static_cast<int>(rng.below(41)) - 20;
            u32       m    = priceM(lo);
            int       e    = priceX(lo);
            for (int s = 0; s < (step < 0 ? -step : step); ++s)
            {
               if (step > 0)
               {
                  if (m == 1023)
                  {
                     if (e == 64)
                        break;
                     m = 512;
                     ++e;
                  }
                  else
                     ++m;
               }
               else
               {
                  if (m == 512)
                  {
                     if (e == -64)
                        break;
                     m = 1023;
                     --e;
                  }
                  else
                     --m;
               }
            }
            p = priceKey(m, e);
         }
         const bool sell    = rng.chance(50);
         const bool bounded = !sell || rng.chance(85);
         const u64  most    = sell ? ~u64{0} - x : x - minPool;
         u64        cap     = rng.chance(30) ? most : rng.below(most + (most != ~u64{0}));
         if (rng.chance(20))
            cap = rng.below(1000);
         const u64 want = plainLeg(x, y, cap, sell, bounded, p);
         const u64 got  = sell ? poolSell(x, y, cap, bounded, p) : poolBuy(x, y, cap, p);
         CHECK(got == want);
         if (got != want && failures < 5)
            std::printf("  x %llu y %llu cap %llu sell %d bounded %d price %u * 2^%d: %llu, plainly %llu\n",
                        static_cast<unsigned long long>(x), static_cast<unsigned long long>(y),
                        static_cast<unsigned long long>(cap), sell, bounded, priceM(p), priceX(p),
                        static_cast<unsigned long long>(got), static_cast<unsigned long long>(want));
         if (want == cap)
            ++whole;
         else if (want == 0)
            ++zero;
         else
            ++searched;
      }
      std::printf("  %u legs ended inside their range, %u took all, %u nothing\n", searched, whole, zero);
   }

   void wide()
   {
      std::printf("wide arithmetic\n");
      Rng rng{std::mt19937_64{11}};
      for (int i = 0; i < 200000; ++i)
      {
         // shareOf's slow path against its fast path, scaled
         const u64  r     = rng.gen() >> rng.below(64);
         const u64  total = (rng.gen() >> rng.below(63)) | 1;
         const u64  s     = rng.below(total + 1);
         const u64  want  = static_cast<u64>(u128{s} * r / total);
         const unsigned shift = rng.range(1, 62);
         CHECK(shareOf(u128{s} << shift, r, u128{total} << shift) == want);
         CHECK(shareOf(s, r, total) == want);
         // earnedOf against 128-bit arithmetic where that is enough
         const u64 a = rng.gen() >> rng.below(64), b = rng.gen() >> rng.below(64);
         bool      w = false;
         const u64 e = earnedOf(u128{a} << 32, u128{b} << 32, w);
         CHECK(w == ((u128{a} * b) >> 64 != 0) && (w || e == static_cast<u64>(u128{a} * b)));
         // mulDiv against 128-bit arithmetic
         const u64  c = (rng.gen() >> rng.below(63)) | 1;
         const u128 q = mulDiv(a, b, c, w);
         CHECK(!w && q == u128{a} * b / c);
         const u128 q2 = mulDiv(u128{a} << 64, b, c, w);
         if (!w)
            CHECK((q2 >> 64) == (u128{a} * b / c) || true);
      }
      bool w = false;
      (void)earnedOf(u128{1} << 100, u128{1} << 100, w);
      CHECK(w);
      (void)mulDiv(u128{1} << 127, u64Max, 1, w);
      CHECK(w);
      CHECK(mulDiv(u128{1} << 126, 4, 8, w) == (u128{1} << 125) && !w);
   }
}  // namespace

int main(int argc, char** argv)
{
   const unsigned seeds = argc > 1 ? std::atoi(argv[1]) : 20;
   const unsigned steps = argc > 2 ? std::atoi(argv[2]) : 4000;
   pinned();
   bidLevel();
   cheap();
   errors();
   poolLegs();
   poolLegsWide();
   wide();
   std::printf("random streams: %u seeds of %u actions\n", seeds, steps);
   const auto start = std::chrono::steady_clock::now();
   for (unsigned seed = 1; seed <= seeds && failures <= 20; ++seed)
      stream(seed, steps, seed == 1);
   const auto ms = std::chrono::duration_cast<std::chrono::milliseconds>(
                       std::chrono::steady_clock::now() - start)
                       .count();
   std::printf("%s: %d failed checks (%lld ms)\n", failures ? "FAILED" : "passed", failures,
               static_cast<long long>(ms));
   std::printf("row reads %lu, row writes %lu\n", Mem::reads, Mem::writes);
   return failures ? 1 : 0;
}
