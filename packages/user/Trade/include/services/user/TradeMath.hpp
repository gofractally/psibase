#pragma once

// The arithmetic of `trade`: exact, in integers, with no dependency on the
// chain. The service, its query service and the tests compile this one file.
//
// Amounts are 64 bits. Everything that is COMPARED is computed as wide as it
// needs (128 bits, saturating where a value can only be larger than anything
// it is compared with); an amount that is paid, received or stored and does
// not fit its type is for the caller to refuse (`overflow`).

#include <cstdint>

namespace UserService
{
   namespace TradeNs
   {
      using u128 = unsigned __int128;

      inline constexpr std::uint64_t feePerMillion = 1000;
      inline constexpr std::uint64_t minOrder      = 10'000;
      inline constexpr std::uint64_t minPool       = 1'000'000;
      inline constexpr unsigned      maxLegs       = 32;
      /// A level's and an order's shares stay below this
      inline constexpr u128 sharesEnd = u128{1} << 127;
      /// At `place`, an open generation with more shares than this for each
      /// atom left is closed first
      inline constexpr std::uint64_t maxSharesPerAtom = 65536;
      inline constexpr u128          u128Max          = ~u128{0};
      inline constexpr std::uint64_t u64Max           = ~std::uint64_t{0};

      /// ceil(a * 1000 / 1000000)
      constexpr std::uint64_t fee(std::uint64_t a)
      {
         return a / 1000 + (a % 1000 != 0);
      }

      // ── Prices ──────────────────────────────────────────────────────────
      //
      // A price is m * 2^x with 512 <= m <= 1023 and -64 <= x <= 64. Every
      // price has one such pair, and the pairs order as (x, m): the largest
      // price of one exponent is below the smallest of the next. So a price
      // is kept as ONE number that sorts as the prices do:
      //    (x + 64) * 1024 + m          18 bits, at most 132,095

      constexpr bool validPrice(std::uint32_t m, std::int32_t x)
      {
         return m >= 512 && m <= 1023 && x >= -64 && x <= 64;
      }
      constexpr std::uint32_t priceKey(std::uint32_t m, std::int32_t x)
      {
         return (static_cast<std::uint32_t>(x + 64) << 10) | m;
      }
      constexpr std::uint32_t priceM(std::uint32_t key)
      {
         return key & 1023;
      }
      constexpr std::int32_t priceX(std::uint32_t key)
      {
         return static_cast<std::int32_t>(key >> 10) - 64;
      }
      inline constexpr std::uint32_t priceKeyEnd = (std::uint32_t{129} << 10);

      /// d * m * 2^x, rounded down or up, for d below 2^65. Exact when it is
      /// below 2^128; anything larger is 2^128 - 1, which is larger than
      /// every value it is compared with (all of them are below 2^127).
      [[gnu::noinline]] constexpr u128 quoteWide(u128 d, std::uint32_t price, bool up)
      {
         const u128         v = d * priceM(price);  // below 2^75
         const std::int32_t x = priceX(price);
         if (x >= 0)
         {
            if (x > 0 && (v >> (128 - x)) != 0)
               return u128Max;
            return v << x;
         }
         const unsigned s = static_cast<unsigned>(-x);  // 1 to 64
         const u128     q = v >> s;
         return (up && (v & ((u128{1} << s) - 1)) != 0) ? q + 1 : q;
      }
      constexpr u128 quoteFloor(u128 d, std::uint32_t price)
      {
         return quoteWide(d, price, false);
      }
      constexpr u128 quoteCeil(u128 d, std::uint32_t price)
      {
         return quoteWide(d, price, true);
      }

      /// floor(r / (m * 2^x)): the most base that `r` quote buys at the price
      constexpr u128 baseFloor(std::uint64_t r, std::uint32_t price)
      {
         const std::uint32_t m = priceM(price);
         const std::int32_t  x = priceX(price);
         if (x >= 0)
            return x >= 64 ? 0 : (r >> x) / m;
         return (u128{r} << (-x)) / m;
      }

      /// Whether a bid level with `r` left can buy: whether the base it can
      /// pay for at its price, floor(r / price), is worth one quote atom
      /// there (amendment 7, G1). A level that cannot is dust.
      constexpr bool canBuy(std::uint64_t r, std::uint32_t price)
      {
         const u128 n = baseFloor(r, price);
         if (n == 0)
            return false;
         if ((n >> 64) != 0)
            return true;  // 2^64 base atoms are worth 2^9 quote at the lowest price
         return quoteFloor(n, price) != 0;
      }

      // ── The pool ────────────────────────────────────────────────────────
      //
      // With K = X * Y (exact: both are 64 bits) and n the base reserve
      // after a leg, the quote reserve after it is ceil(K / n) for a buy
      // (n = X - dx, the taker pays ceil(Y * dx / (X - dx))) and for a sell
      // (n = X + dx, the taker receives floor(Y * dx / (X + dx))) alike:
      //    Y + ceil(Y * dx / n) = ceil(Y * (n + dx) / n) = ceil(K / n)
      //    Y - floor(Y * dx / n) = ceil(Y * (n - dx) / n) = ceil(K / n)

      constexpr u128 quoteReserveAt(u128 k, u128 n)
      {
         const u128 q = k / n;
         return q + (q * n != k);
      }

      // The largest dx of a pool leg is the end of a run: `fits(dx)` holds up
      // to it and for none above. It is found by bisection, which is exact
      // whatever it starts from; what makes it short is where it starts. With
      // a bound P the leg ends where the pool's price is P, where the base
      // reserve is sqrt(K / P): `near` works that out in integers, a little
      // roughly, and the search first steps outward from there (1, 2, 4, ...)
      // until it has the end between two probes. A leg that would have taken
      // some forty divisions of 128 bits takes about seven.

      /// About sqrt(K / (m * 2^x)), by Newton's rule from `from`; 0 when it
      /// is not worth knowing (the quotient does not fit)
      constexpr u128 near(u128 k, std::uint32_t price, std::uint64_t from)
      {
         u128               t = k / priceM(price);
         const std::int32_t x = priceX(price);
         if (x >= 0)
            t >>= x;
         else if ((t >> (128 + x)) != 0)
            return 0;
         else
            t <<= -x;
         if (from == 0)
            return 0;
         // One step lands at or above the root wherever it starts; from
         // there the steps only come down
         u128 r = (u128{from} + t / from) >> 1;
         for (int i = 0; i < 8 && r != 0; ++i)
         {
            const u128 next = (r + t / r) >> 1;
            if (next >= r)
               break;
            r = next;
         }
         return r;
      }

      /// The largest dx in [0, hi] that fits, where every dx up to it fits
      /// and none above does, and 0 needs no fitting. `guess` is where to
      /// look first.
      template <typename Fits>
      constexpr std::uint64_t largest(std::uint64_t hi, u128 guess, Fits&& fits)
      {
         std::uint64_t lo = 0;  // every dx <= lo fits, none above hi does
         if (guess != 0 && lo < hi)
         {
            std::uint64_t at = guess < hi ? static_cast<std::uint64_t>(guess) : hi;
            if (fits(at))
            {
               // upward: the end is at `at` or above
               lo = at;
               for (std::uint64_t step = 1; lo < hi; step <<= 1)
               {
                  at = hi - lo > step ? lo + step : hi;
                  if (!fits(at))
                  {
                     hi = at - 1;
                     break;
                  }
                  lo = at;
                  if (step >> 62)
                     break;
               }
            }
            else
            {
               // downward: the end is below `at`
               hi = at - 1;
               for (std::uint64_t step = 1; lo < hi; step <<= 1)
               {
                  at = hi - lo > step ? hi - step : lo;
                  if (at == lo || fits(at))
                  {
                     lo = at;
                     break;
                  }
                  hi = at - 1;
                  if (step >> 62)
                     break;
               }
            }
         }
         while (lo < hi)
         {
            const std::uint64_t mid = lo + (hi - lo + 1) / 2;
            if (fits(mid))
               lo = mid;
            else
               hi = mid - 1;
         }
         return lo;
      }

      /// The largest dx <= cap of a pool leg. A buy takes dx base out: after
      /// it the pool must not be dearer than `bound`, quoteFloor(X - dx,
      /// bound) >= the quote reserve then (`cap` is at most X - minPool). A
      /// sell puts dx base in: after it the quote reserve must be at least
      /// minPool and, with a bound, the pool not cheaper than it,
      /// quoteCeil(X + dx, bound) <= the quote reserve. 0: no dx at all.
      /// (One function for both, and not inlined: it is the largest piece
      /// of arithmetic the service has.)
      [[gnu::noinline]] constexpr std::uint64_t poolLeg(std::uint64_t x,
                                                        std::uint64_t y,
                                                        std::uint64_t cap,
                                                        bool          sell,
                                                        bool          bounded,
                                                        std::uint32_t bound)
      {
         const u128 k    = u128{x} * y;
         const auto fits = [&](std::uint64_t dx)
         {
            const u128 n = sell ? u128{x} + dx : u128{x - dx};
            const u128 r = quoteReserveAt(k, n);
            if (!sell)
               return quoteFloor(n, bound) >= r;
            return r >= minPool && (!bounded || quoteCeil(n, bound) <= r);
         };
         if (cap == 0 || fits(cap))
            return cap;
         // Where the leg ends: just short of the base reserve at the bound
         // (below X for a buy, above it for a sell); with no bound, where
         // the quote reserve would fall under minPool
         const u128 n     = bounded ? near(k, bound, x) : k / minPool;
         u128       guess = 0;
         if (n != 0)
         {
            if (sell)
               guess = n > u128{x} + 1 ? n - x - 1 : 0;
            else
               guess = n + 1 < x ? x - n - 1 : 0;
         }
         return largest(cap - 1, guess, fits);
      }
      constexpr std::uint64_t poolBuy(std::uint64_t x,
                                      std::uint64_t y,
                                      std::uint64_t cap,
                                      std::uint32_t bound)
      {
         return poolLeg(x, y, cap, false, true, bound);
      }
      constexpr std::uint64_t poolSell(std::uint64_t x,
                                       std::uint64_t y,
                                       std::uint64_t cap,
                                       bool          bounded,
                                       std::uint32_t bound)
      {
         return poolLeg(x, y, cap, true, bounded, bound);
      }

      // ── Levels and orders ───────────────────────────────────────────────

      /// floor(a * b / c) for c > 0. `wide` is set when it does not fit 128
      /// bits (the result is then meaningless).
      constexpr u128 mulDiv(u128 a, std::uint64_t b, std::uint64_t c, bool& wide)
      {
         const u128 p0 = u128{static_cast<std::uint64_t>(a)} * b;
         const u128 p1 = u128{static_cast<std::uint64_t>(a >> 64)} * b;
         // a * b = w2 : w1 : w0
         const std::uint64_t w0  = static_cast<std::uint64_t>(p0);
         const u128          mid = (p0 >> 64) + static_cast<std::uint64_t>(p1);
         const std::uint64_t w1  = static_cast<std::uint64_t>(mid);
         const std::uint64_t w2  = static_cast<std::uint64_t>((p1 >> 64) + (mid >> 64));
         wide                    = w2 >= c;
         if (wide)
            return 0;
         const u128          cur1 = (u128{w2} << 64) | w1;
         const std::uint64_t q1   = static_cast<std::uint64_t>(cur1 / c);
         const std::uint64_t r1   = static_cast<std::uint64_t>(cur1 - u128{q1} * c);
         const u128          cur0 = (u128{r1} << 64) | w0;
         const std::uint64_t q0   = static_cast<std::uint64_t>(cur0 / c);
         return (u128{q1} << 64) | q0;
      }

      /// The shares an order of `amount` gets in a generation that holds `r`
      /// for `s` shares (both above 0): floor(amount * s / r). `wide`: not
      /// below 2^128.
      constexpr u128 sharesFor(std::uint64_t amount, u128 s, std::uint64_t r, bool& wide)
      {
         return mulDiv(s, amount, r, wide);
      }

      /// floor(s * r / total) for s <= total, total > 0: what an order's
      /// shares are worth of what its generation has left. At most r.
      constexpr std::uint64_t shareOf(u128 s, std::uint64_t r, u128 total)
      {
         if ((total >> 64) == 0)
            return static_cast<std::uint64_t>(u128{static_cast<std::uint64_t>(s)} * r / total);
         // The quotient q is at most r: the largest q with q * total <= s * r,
         // both sides 192 bits wide.
         const u128          n0 = u128{static_cast<std::uint64_t>(s)} * r;
         const u128          n1 = u128{static_cast<std::uint64_t>(s >> 64)} * r + (n0 >> 64);
         const std::uint64_t nl = static_cast<std::uint64_t>(n0);  // s * r = n1 : nl
         const auto          notAbove = [&](std::uint64_t q)
         {
            const u128          t0 = u128{static_cast<std::uint64_t>(total)} * q;
            const u128          t1 = u128{static_cast<std::uint64_t>(total >> 64)} * q + (t0 >> 64);
            const std::uint64_t tl = static_cast<std::uint64_t>(t0);
            return t1 < n1 || (t1 == n1 && tl <= nl);
         };
         std::uint64_t lo = 0, hi = r;
         while (lo < hi)
         {
            const std::uint64_t mid = lo + (hi - lo + 1) / 2;
            if (notAbove(mid))
               lo = mid;
            else
               hi = mid - 1;
         }
         return lo;
      }

      /// floor(s * d / 2^64): what `s` shares earned while the proceeds per
      /// share grew by `d`. `wide`: it does not fit 64 bits.
      constexpr std::uint64_t earnedOf(u128 s, u128 d, bool& wide)
      {
         const std::uint64_t sl = static_cast<std::uint64_t>(s), sh = static_cast<std::uint64_t>(s >> 64);
         const std::uint64_t dl = static_cast<std::uint64_t>(d), dh = static_cast<std::uint64_t>(d >> 64);
         const u128          a = u128{sl} * dl;
         const u128          b = u128{sl} * dh;
         const u128          c = u128{sh} * dl;
         const u128          e = u128{sh} * dh;
         // s * d = w3 : w2 : w1 : w0; the result is w3 : w2 : w1
         const u128 m1 = (a >> 64) + static_cast<std::uint64_t>(b) + static_cast<std::uint64_t>(c);
         const u128 m2 = (m1 >> 64) + (b >> 64) + (c >> 64) + static_cast<std::uint64_t>(e);
         const u128 m3 = (m2 >> 64) + (e >> 64);
         wide          = static_cast<std::uint64_t>(m2) != 0 || m3 != 0;
         return static_cast<std::uint64_t>(m1);
      }

      /// floor(q * 2^64 / s): what a fill of `q` adds to the proceeds per
      /// share of a generation with `s` shares (s > 0)
      constexpr u128 accStep(std::uint64_t q, u128 s)
      {
         return (u128{q} << 64) / s;
      }

      /// ceil(a * b / c) for c > 0, as wide as it comes (below 2^128)
      constexpr u128 mulDivCeil(std::uint64_t a, std::uint64_t b, std::uint64_t c)
      {
         const u128 n = u128{a} * b;
         const u128 q = n / c;
         return q + (q * c != n);
      }
      /// floor(a * b / c) for c > 0
      constexpr u128 mulDivFloor(std::uint64_t a, std::uint64_t b, std::uint64_t c)
      {
         return u128{a} * b / c;
      }
   }  // namespace TradeNs
}  // namespace UserService
