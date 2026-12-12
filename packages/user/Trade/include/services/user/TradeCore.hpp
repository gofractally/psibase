#pragma once

// The rules of `trade`, written once against a host `H` that stands for the
// chain: the service's rows, the token service, the events and the index
// request. On chain `H` is the node (Trade.cpp); in the native tests it is a
// few maps. Nothing here allocates, loops over a table or keeps more than a
// handful of rows on the stack.
//
// What `H` gives (all static):
//    get(key, keyLen, out, cap) -> size of the row, or ~0u when there is none
//    put(key, keyLen, value, size), del(key, keyLen)
//    first(key, keyLen, match, keyOut, keyCap, out, cap) -> the first row at or
//       after `key` whose first `match` bytes are the key's
//    last(prefix, len, out, cap) -> the last row that starts with `prefix`
//    takeIn(account, token, amount), payOut(account, token, amount)
//    fail(text): refuses the action; does not return
//    the events: marketCreated, poolChanged, levelChanged, balanceChanged,
//       orderChanged, poolShareChanged, and activity(a, traded or null), which
//       is also what goes to the index service

#include <services/user/TradeTables.hpp>

namespace UserService
{
   namespace TradeNs
   {
      struct TradedRec
      {
         std::uint32_t market   = 0;
         std::uint8_t  side     = 0;
         std::uint64_t base     = 0;
         std::uint64_t quote    = 0;
         std::uint64_t fee      = 0;
         std::uint64_t poolBase = 0;
         std::uint32_t legs     = 0;
      };

      struct ActivityRec
      {
         std::uint64_t account = 0;
         std::uint32_t market  = 0;
         std::uint8_t  kind    = 0;
         std::uint32_t token   = 0;
         std::uint64_t amount  = 0;
         std::uint64_t base    = 0;
         std::uint64_t quote   = 0;
         std::uint64_t fee     = 0;
         std::uint64_t order   = 0;
      };

      struct TakeOut
      {
         std::uint64_t base  = 0;
         std::uint64_t quote = 0;
         std::uint64_t fee   = 0;
         std::uint64_t order = 0;
      };

      namespace ActivityKind
      {
         inline constexpr std::uint8_t deposit  = 0;
         inline constexpr std::uint8_t withdraw = 1;
         inline constexpr std::uint8_t create   = 2;
         inline constexpr std::uint8_t join     = 3;
         inline constexpr std::uint8_t leave    = 4;
         inline constexpr std::uint8_t place    = 5;
         inline constexpr std::uint8_t cancel   = 6;
         inline constexpr std::uint8_t claim    = 7;
         inline constexpr std::uint8_t take     = 8;
      }  // namespace ActivityKind

      inline constexpr std::uint8_t sideBid = 0, sideAsk = 1;
      inline constexpr std::uint8_t takeBuy = 0, takeSell = 1;

      template <typename H>
      struct Core
      {
         // ── rows ─────────────────────────────────────────────────────────
         template <typename Row>
         static bool get(const Key& k, Row& row)
         {
            return H::get(k.b, k.n, &row, Row::size) != ~std::uint32_t{0};
         }
         template <typename Row>
         static void put(const Key& k, const Row& row)
         {
            H::put(k.b, k.n, &row, Row::size);
         }
         static void del(const Key& k) { H::del(k.b, k.n); }
         static std::uint64_t get64(const Key& k)
         {
            std::uint64_t v = 0;
            H::get(k.b, k.n, &v, 8);
            return v;
         }
         /// A balance or a count of shares: no row at zero
         static void put64(const Key& k, std::uint64_t v)
         {
            if (v)
               H::put(k.b, k.n, &v, 8);
            else
               H::del(k.b, k.n);
         }
         /// Writes the balance if it changed, and says so to its account
         static void settle(std::uint64_t account,
                            std::uint32_t token,
                            std::uint64_t before,
                            std::uint64_t after)
         {
            if (before == after)
               return;
            put64(balanceKey(account, token), after);
            H::balanceChanged(account, token, after);
         }
         static std::uint64_t add(std::uint64_t a, u128 b)
         {
            const u128 sum = u128{a} + b;
            if (sum > u64Max)
               H::fail("overflow");
            return static_cast<std::uint64_t>(sum);
         }

         /// The generation an order of a level belongs to: the open one in
         /// the book, or a closed one
         struct Found
         {
            GenRow gen;
            bool   open = false;
         };
         static Found generationOf(const OrderRow& o)
         {
            Found f;
            if (get(bookKey(o.market, o.side(), o.price()), f.gen) && f.gen.g == o.g)
            {
               f.open = true;
               return f;
            }
            if (!get(closedKey(o.market, o.side(), o.price(), o.g), f.gen))
               H::fail("no generation");  // cannot be: an order's generation is kept
            return f;
         }
         /// An order of a closed generation went: the row goes with its last
         /// order, unless the level still needs it for its number
         static void leaveClosed(const OrderRow& o, GenRow& gen)
         {
            const Key k = closedKey(o.market, o.side(), o.price(), o.g);
            --gen.n;
            if ((gen.n & GenRow::count) == 0 && !(gen.n & GenRow::newest))
               del(k);
            else
               put(k, gen);
         }
         static void removeOrder(std::uint64_t id, const OrderRow& o)
         {
            del(orderKey(id));
            del(mineKey(o.owner, o.market, id));
         }

         // ── the token service ────────────────────────────────────────────
         static void deposit(std::uint64_t sender, std::uint32_t token, std::uint64_t amount)
         {
            if (amount == 0)
               H::fail("zero amount");
            H::takeIn(sender, token, amount);
            const Key           k      = balanceKey(sender, token);
            const std::uint64_t before = get64(k);
            const std::uint64_t after  = add(before, amount);
            put64(k, after);
            H::balanceChanged(sender, token, after);
            H::activity(ActivityRec{sender, 0, ActivityKind::deposit, token, amount, 0, 0, 0, 0},
                        nullptr);
         }

         static void withdraw(std::uint64_t sender, std::uint32_t token, std::uint64_t amount)
         {
            if (amount == 0)
               H::fail("zero amount");
            const Key           k      = balanceKey(sender, token);
            const std::uint64_t before = get64(k);
            if (before < amount)
               H::fail("insufficient balance");
            put64(k, before - amount);
            H::payOut(sender, token, amount);
            H::balanceChanged(sender, token, before - amount);
            H::activity(ActivityRec{sender, 0, ActivityKind::withdraw, token, amount, 0, 0, 0, 0},
                        nullptr);
         }

         // ── the pool ─────────────────────────────────────────────────────
         static std::uint32_t create(std::uint64_t sender,
                                     std::uint32_t base,
                                     std::uint32_t quote,
                                     std::uint64_t x0,
                                     std::uint64_t y0)
         {
            if (base == quote)
               H::fail("same token");
            if (x0 < minPool || y0 < minPool)
               H::fail("pool too small");
            const std::uint64_t haveBase = get64(balanceKey(sender, base));
            if (haveBase < x0)
               H::fail("insufficient balance");
            const std::uint64_t haveQuote = get64(balanceKey(sender, quote));
            if (haveQuote < y0)
               H::fail("insufficient balance");

            ConfigRow cfg;
            get(configKey(), cfg);
            if (cfg.lastMarket == ~std::uint32_t{0})
               H::fail("overflow");
            const std::uint32_t id = ++cfg.lastMarket;
            put(configKey(), cfg);

            MarketRow mk;
            mk.x     = x0;
            mk.y     = y0;
            mk.t     = x0;
            mk.base  = base;
            mk.quote = quote;
            put(marketKey(id), mk);
            put64(shareKey(sender, id), x0);

            H::marketCreated(id, base, quote);
            H::poolChanged(id, mk);
            settle(sender, base, haveBase, haveBase - x0);
            settle(sender, quote, haveQuote, haveQuote - y0);
            H::poolShareChanged(sender, id, x0);
            H::activity(ActivityRec{sender, id, ActivityKind::create, 0, 0, x0, y0, 0, 0}, nullptr);
            return id;
         }

         static void join(std::uint64_t sender, std::uint32_t market, std::uint64_t shares)
         {
            MarketRow mk;
            if (!get(marketKey(market), mk))
               H::fail("no market");
            if (shares == 0)
               H::fail("zero amount");
            // What the shares cost of each reserve and of each pot, rounded
            // against the one who joins
            const u128 inX  = mulDivCeil(mk.x, shares, mk.t);
            const u128 inY  = mulDivCeil(mk.y, shares, mk.t);
            const u128 potX = mulDivCeil(mk.fx, shares, mk.t);
            const u128 potY = mulDivCeil(mk.fy, shares, mk.t);
            // (compared as wide as they come: each may be near 2^128)
            const std::uint64_t haveBase = get64(balanceKey(sender, mk.base));
            if (inX > haveBase || potX > haveBase - inX)
               H::fail("insufficient balance");
            const std::uint64_t haveQuote = get64(balanceKey(sender, mk.quote));
            if (inY > haveQuote || potY > haveQuote - inY)
               H::fail("insufficient balance");
            mk.x  = add(mk.x, inX);
            mk.y  = add(mk.y, inY);
            mk.fx = add(mk.fx, potX);
            mk.fy = add(mk.fy, potY);
            mk.t  = add(mk.t, shares);
            const Key           sk   = shareKey(sender, market);
            const std::uint64_t mine = add(get64(sk), shares);
            put(marketKey(market), mk);
            put64(sk, mine);

            const std::uint64_t paidBase  = static_cast<std::uint64_t>(inX + potX);
            const std::uint64_t paidQuote = static_cast<std::uint64_t>(inY + potY);
            H::poolChanged(market, mk);
            settle(sender, mk.base, haveBase, haveBase - paidBase);
            settle(sender, mk.quote, haveQuote, haveQuote - paidQuote);
            H::poolShareChanged(sender, market, mine);
            H::activity(
                ActivityRec{sender, market, ActivityKind::join, 0, 0, paidBase, paidQuote, 0, 0},
                nullptr);
         }

         static void leave(std::uint64_t sender, std::uint32_t market, std::uint64_t shares)
         {
            MarketRow mk;
            if (!get(marketKey(market), mk))
               H::fail("no market");
            const Key           sk   = shareKey(sender, market);
            const std::uint64_t mine = get64(sk);
            if (shares == 0 || mine < shares)
               H::fail("insufficient shares");
            // (each is at most what it is a part of: shares <= t)
            const auto outX  = static_cast<std::uint64_t>(mulDivFloor(mk.x, shares, mk.t));
            const auto outY  = static_cast<std::uint64_t>(mulDivFloor(mk.y, shares, mk.t));
            const auto potX  = static_cast<std::uint64_t>(mulDivFloor(mk.fx, shares, mk.t));
            const auto potY  = static_cast<std::uint64_t>(mulDivFloor(mk.fy, shares, mk.t));
            if (mk.x - outX < minPool || mk.y - outY < minPool)
               H::fail("pool too small");
            const std::uint64_t haveBase  = get64(balanceKey(sender, mk.base));
            const std::uint64_t haveQuote = get64(balanceKey(sender, mk.quote));
            const std::uint64_t gotBase   = add(outX, potX);
            const std::uint64_t gotQuote  = add(outY, potY);
            const std::uint64_t newBase   = add(haveBase, gotBase);
            const std::uint64_t newQuote  = add(haveQuote, gotQuote);
            mk.x -= outX;
            mk.y -= outY;
            mk.fx -= potX;
            mk.fy -= potY;
            mk.t -= shares;
            put(marketKey(market), mk);
            put64(sk, mine - shares);

            H::poolChanged(market, mk);
            settle(sender, mk.base, haveBase, newBase);
            settle(sender, mk.quote, haveQuote, newQuote);
            H::poolShareChanged(sender, market, mine - shares);
            H::activity(
                ActivityRec{sender, market, ActivityKind::leave, 0, 0, gotBase, gotQuote, 0, 0},
                nullptr);
         }

         // ── resting orders ───────────────────────────────────────────────

         /// Whether a resting order at `price` would trade at once with the
         /// pool: whether a take of one base atom bounded by the price would
         /// be possible
         static bool crossesPool(const MarketRow& mk, std::uint8_t side, std::uint32_t price)
         {
            const u128 k = u128{mk.x} * mk.y;
            if (side == sideBid)
            {
               if (mk.x - 1 < minPool)
                  return false;
               return quoteFloor(mk.x - 1, price) >= quoteReserveAt(k, mk.x - 1);
            }
            const u128 n = u128{mk.x} + 1;
            const u128 r = quoteReserveAt(k, n);
            return r >= minPool && quoteCeil(n, price) <= r;
         }

         /// The best level of a side of the book
         struct Top
         {
            bool          have   = false;
            bool          loaded = false;
            bool          dirty  = false;
            std::uint32_t price  = 0;
            GenRow        gen;
         };
         static void loadTop(Top& top, std::uint32_t market, std::uint8_t side)
         {
            if (top.loaded)
               return;
            const Key    k = bookSideKey(market, side);
            std::uint8_t found[12];
            top.have   = H::first(k.b, k.n, k.n, found, sizeof(found), &top.gen, GenRow::size);
            top.loaded = true;
            top.dirty  = false;
            if (top.have)
               top.price = bookPrice(side, readU24(found + 6));
         }

         /// The rules of `place` from the amount on. `mk` and `have` (the
         /// sender's balance of the asset offered) are as the action has them
         /// so far; `have` is reduced. With `soft` a refusal is no failure:
         /// nothing is placed and 0 is returned (the remainder of a take).
         static std::uint64_t placeAt(std::uint64_t    sender,
                                      std::uint32_t    market,
                                      const MarketRow& mk,
                                      std::uint8_t     side,
                                      std::uint32_t    price,
                                      std::uint64_t    amount,
                                      std::uint64_t&   have,
                                      bool             soft)
         {
#define TRADE_REFUSE(text) \
   do                      \
   {                       \
      if (soft)            \
         return 0;         \
      H::fail(text);       \
   } while (0)
            if (amount < minOrder)
               TRADE_REFUSE("order too small");
            if (have < amount)
               TRADE_REFUSE("insufficient balance");
            if (crossesPool(mk, side, price))
               TRADE_REFUSE("would cross");
            {
               Top other;
               loadTop(other, market, side ^ 1);
               if (other.have && (side == sideBid ? price >= other.price : price <= other.price))
                  TRADE_REFUSE("would cross");
            }

            const Key bk = bookKey(market, side, price);
            GenRow    gen;
            const bool inBook = get(bk, gen);
            // A generation with almost nothing left for its shares is not
            // joined: it is closed as it is and the next one opened
            const bool closeFirst = inBook && gen.s > u128{gen.r} * maxSharesPerAtom;
            u128       s          = amount;
            if (inBook && !closeFirst)
            {
               bool wide = false;
               s         = sharesFor(amount, gen.s, gen.r, wide);
               if (!wide && s == 0)
                  TRADE_REFUSE("order too small");
               if (wide || gen.s + s >= sharesEnd || gen.r + amount < gen.r)
                  TRADE_REFUSE("overflow");
            }
            ConfigRow cfg;
            get(configKey(), cfg);
            if (cfg.lastOrder == u64Max)
               TRADE_REFUSE("overflow");
#undef TRADE_REFUSE

            // Every check is passed: from here on the order is placed.
            if (closeFirst)
            {
               put(closedKey(market, side, price, gen.g), gen);
               H::levelChanged(market, side, price, gen, false);
               gen = GenRow{.g = gen.g + 1};
            }
            else if (!inBook)
            {
               // The level's newest generation, if it has had one
               const Key lk = closedLevelKey(market, side, price);
               GenRow    old;
               if (H::last(lk.b, lk.n, &old, GenRow::size))
               {
                  const Key ok = closedKey(market, side, price, old.g);
                  if (old.n & GenRow::empty)
                  {
                     gen = GenRow{.acc = old.acc, .g = old.g};
                     del(ok);
                  }
                  else
                  {
                     gen = GenRow{.g = old.g + 1};
                     old.n &= ~GenRow::newest;
                     if (old.n == 0)
                        del(ok);
                     else
                        put(ok, old);
                  }
               }
               else
                  gen = GenRow{};
            }
            gen.r += amount;
            gen.s += s;
            ++gen.n;
            put(bk, gen);

            const std::uint64_t id = ++cfg.lastOrder;
            put(configKey(), cfg);
            OrderRow o;
            o.s        = s;
            o.acc0     = gen.acc;
            o.owner    = sender;
            o.taken    = 0;
            o.market   = market;
            o.g        = gen.g;
            o.level    = (std::uint32_t{side} << 24) | price;
            o.offered  = side == sideBid ? mk.quote : mk.base;
            o.proceeds = side == sideBid ? mk.base : mk.quote;
            put(orderKey(id), o);
            const Key ik = mineKey(sender, market, id);
            H::put(ik.b, ik.n, nullptr, 0);
            have -= amount;

            H::levelChanged(market, side, price, gen, true);
            H::orderChanged(id, o, 0, true);
            return id;
         }

         static std::uint64_t place(std::uint64_t sender,
                                    std::uint32_t market,
                                    std::uint8_t  side,
                                    std::uint32_t m,
                                    std::int32_t  x,
                                    std::uint64_t amount)
         {
            MarketRow mk;
            if (!get(marketKey(market), mk))
               H::fail("no market");
            if (side > 1)
               H::fail("bad side");
            if (!validPrice(m, x))
               H::fail("bad price");
            const std::uint32_t token  = side == sideBid ? mk.quote : mk.base;
            const std::uint64_t before = get64(balanceKey(sender, token));
            std::uint64_t       have   = before;
            const std::uint64_t id =
                placeAt(sender, market, mk, side, priceKey(m, x), amount, have, false);
            settle(sender, token, before, have);
            H::activity(ActivityRec{sender, market, ActivityKind::place, 0, 0,
                                    side == sideAsk ? amount : 0, side == sideBid ? amount : 0, 0,
                                    id},
                        nullptr);
            return id;
         }

         /// `cancel` (the order goes) and `claim` (it stays while its
         /// generation is open)
         static void settleOrder(std::uint64_t sender, std::uint64_t id, bool cancel)
         {
            OrderRow o;
            if (!get(orderKey(id), o))
               H::fail("no order");
            if (o.owner != sender)
               H::fail("not owner");
            Found            f = generationOf(o);
            const OrderWorth w = worth(o, f.gen);
            if (w.wide)
               H::fail("overflow");
            const std::uint8_t  side  = o.side();
            const std::uint32_t price = o.price();
            std::uint64_t       back  = 0;  // of the asset offered
            const bool          gone  = cancel || !f.open;
            if (!gone && w.claimable == 0)
               H::fail("nothing done");
            // (both balances are checked before anything is written)
            const std::uint64_t haveProceeds = get64(balanceKey(sender, o.proceeds));
            const std::uint64_t newProceeds  = add(haveProceeds, w.claimable);
            std::uint64_t       haveOffered  = 0, newOffered = 0;
            if (gone)
            {
               back        = w.remaining;
               haveOffered = get64(balanceKey(sender, o.offered));
               newOffered  = add(haveOffered, back);
            }

            if (!gone)
            {
               o.taken += w.claimable;
               put(orderKey(id), o);
            }
            else if (f.open)
            {
               const Key bk = bookKey(o.market, side, price);
               f.gen.r -= back;
               f.gen.s -= o.s;
               --f.gen.n;
               if (f.gen.s != 0)
               {
                  put(bk, f.gen);
                  H::levelChanged(o.market, side, price, f.gen, true);
               }
               else
               {
                  // Its last order: what is left is dust nobody owns, and
                  // the generation is closed; with nothing left it stays
                  // open, off the book, for the level's next order.
                  del(bk);
                  const bool dust = f.gen.r != 0;
                  H::levelChanged(o.market, side, price, f.gen, !dust);
                  f.gen.n = GenRow::newest | (dust ? 0 : GenRow::empty);
                  put(closedKey(o.market, side, price, o.g), f.gen);
               }
               removeOrder(id, o);
            }
            else
            {
               // A closed generation is frozen: it pays by its final figures
               leaveClosed(o, f.gen);
               removeOrder(id, o);
            }

            if (gone)
               settle(sender, o.offered, haveOffered, newOffered);
            settle(sender, o.proceeds, haveProceeds, newProceeds);
            H::orderChanged(id, o, o.taken + (gone ? w.claimable : 0), !gone);
            const bool          bidOrder  = side == sideBid;
            const std::uint64_t paidBase  = bidOrder ? w.claimable : back;
            const std::uint64_t paidQuote = bidOrder ? back : w.claimable;
            H::activity(ActivityRec{sender, o.market,
                                    cancel ? ActivityKind::cancel : ActivityKind::claim, 0, 0,
                                    paidBase, paidQuote, 0, id},
                        nullptr);
         }

         // ── take ─────────────────────────────────────────────────────────

         /// The level at the top of the side a take works on is closed:
         /// off the book, kept for its orders
         static void closeTop(Top& top, std::uint32_t market, std::uint8_t side)
         {
            del(bookKey(market, side, top.price));
            H::levelChanged(market, side, top.price, top.gen, false);
            top.gen.n |= GenRow::newest;
            put(closedKey(market, side, top.price, top.gen.g), top.gen);
            top.loaded = false;
            top.dirty  = false;
         }

         static TakeOut take(std::uint64_t sender,
                             std::uint32_t market,
                             std::uint8_t  side,
                             std::uint64_t amount,
                             bool          hasLimit,
                             std::uint32_t limitM,
                             std::int32_t  limitX,
                             bool          rest)
         {
            MarketRow mk;
            if (!get(marketKey(market), mk))
               H::fail("no market");
            if (side > 1)
               H::fail("bad side");
            if (amount == 0)
               H::fail("zero amount");
            if (hasLimit && !validPrice(limitM, limitX))
               H::fail("bad price");
            const std::uint32_t limit = hasLimit ? priceKey(limitM, limitX) : 0;
            const bool          buy   = side == takeBuy;
            // A buy takes from the asks, a sell from the bids
            const std::uint8_t  bookSide  = buy ? sideAsk : sideBid;
            const std::uint64_t haveBase  = get64(balanceKey(sender, mk.base));
            const std::uint64_t haveQuote = get64(balanceKey(sender, mk.quote));

            std::uint64_t left     = amount;
            unsigned      work     = 0;  // legs and levels passed over: at most maxLegs
            std::uint32_t legs     = 0;
            std::uint64_t base     = 0;  // base traded
            std::uint64_t poolBase = 0;  // of it, with the pool
            u128          quote    = 0;  // quote traded
            u128          fees     = 0;  // in the asset the taker pays
            Top           top;

            while (left != 0 && work < maxLegs)
            {
               if (buy)
               {
                  loadTop(top, market, bookSide);
                  if (hasLimit && !(quoteFloor(mk.x, limit) > mk.y) &&
                      (!top.have || top.price > limit))
                     break;
                  if (!top.have || quoteFloor(mk.x, top.price) > mk.y)
                  {
                     // The pool is cheaper than the best level: as much of
                     // it as leaves it not dearer than the level or the limit
                     std::uint64_t cap = mk.x - minPool;
                     if (cap > left)
                        cap = left;
                     std::uint64_t dx = cap;
                     if (top.have || hasLimit)
                        dx = poolBuy(mk.x, mk.y, cap,
                                     !top.have || (hasLimit && limit < top.price) ? limit
                                                                                  : top.price);
                     if (dx != 0)
                     {
                        const u128 newY = quoteReserveAt(u128{mk.x} * mk.y, mk.x - dx);
                        if (newY > u64Max)
                           H::fail("overflow");
                        const std::uint64_t dy = static_cast<std::uint64_t>(newY) - mk.y;
                        const std::uint64_t f  = fee(dy);
                        quote += dy;
                        fees += f;
                        if (quote + fees > haveQuote)
                           H::fail("insufficient balance");
                        mk.fy = add(mk.fy, f);
                        mk.x -= dx;
                        mk.y = static_cast<std::uint64_t>(newY);
                        left -= dx;
                        base += dx;
                        poolBase += dx;
                        ++work;
                        ++legs;
                        continue;
                     }
                     // Nothing of the pool within the bound: on to the level
                  }
                  if (!top.have || (hasLimit && top.price > limit))
                     break;
                  const std::uint64_t d = left < top.gen.r ? left : top.gen.r;
                  const u128          q = quoteCeil(d, top.price);
                  if (q > u64Max)
                     H::fail("overflow");
                  const std::uint64_t f = fee(static_cast<std::uint64_t>(q));
                  quote += q;
                  fees += f;
                  if (quote + fees > haveQuote)
                     H::fail("insufficient balance");
                  const u128 step = accStep(static_cast<std::uint64_t>(q), top.gen.s);
                  if (top.gen.acc + step < top.gen.acc)
                     H::fail("overflow");
                  mk.fy = add(mk.fy, f);
                  top.gen.acc += step;
                  top.gen.r -= d;
                  left -= d;
                  base += d;
                  ++work;
                  ++legs;
                  if (top.gen.r == 0)
                     closeTop(top, market, bookSide);
                  else
                     top.dirty = true;
               }
               else
               {
                  // The best bid that can buy; one that cannot is closed as
                  // it is and passed over, which counts as work
                  for (;;)
                  {
                     loadTop(top, market, bookSide);
                     if (!top.have || canBuy(top.gen.r, top.price))
                        break;
                     closeTop(top, market, bookSide);
                     if (++work == maxLegs)
                        break;
                  }
                  if (work == maxLegs)
                     break;
                  if (hasLimit && !(quoteCeil(mk.x, limit) < mk.y) &&
                      (!top.have || top.price < limit))
                     break;
                  if (!top.have || quoteCeil(mk.x, top.price) < mk.y)
                  {
                     // The pool pays better than the best level: as much as
                     // leaves it not cheaper than the level or the limit
                     const bool          bounded = top.have || hasLimit;
                     const std::uint32_t bound =
                         !top.have || (hasLimit && limit > top.price) ? limit : top.price;
                     const std::uint64_t dx = poolSell(mk.x, mk.y, left, bounded, bound);
                     if (dx != 0)
                     {
                        const u128 newX = u128{mk.x} + dx;
                        const auto newY =
                            static_cast<std::uint64_t>(quoteReserveAt(u128{mk.x} * mk.y, newX));
                        // (a pool leg that would pay the taker nothing is
                        // not made: on to the level, as when the pool is
                        // at the bound)
                        if (newY != mk.y)
                        {
                           if (newX > u64Max)
                              H::fail("overflow");
                           const std::uint64_t f = fee(dx);
                           fees += f;
                           if (u128{base} + dx + fees > haveBase)
                              H::fail("insufficient balance");
                           mk.fx = add(mk.fx, f);
                           quote += mk.y - newY;
                           mk.x = static_cast<std::uint64_t>(newX);
                           mk.y = newY;
                           left -= dx;
                           base += dx;
                           poolBase += dx;
                           ++work;
                           ++legs;
                           continue;
                        }
                     }
                  }
                  if (!top.have || (hasLimit && top.price < limit))
                     break;
                  const u128          can = baseFloor(top.gen.r, top.price);
                  const std::uint64_t d   = can < left ? static_cast<std::uint64_t>(can) : left;
                  const auto          q   = static_cast<std::uint64_t>(quoteFloor(d, top.price));
                  // A level leg that would pay the taker nothing is not
                  // made: the take ends here, as at its limit
                  if (q == 0)
                     break;
                  const std::uint64_t f = fee(d);
                  fees += f;
                  if (u128{base} + d + fees > haveBase)
                     H::fail("insufficient balance");
                  const u128 step = accStep(d, top.gen.s);
                  if (top.gen.acc + step < top.gen.acc)
                     H::fail("overflow");
                  mk.fx = add(mk.fx, f);
                  top.gen.acc += step;
                  top.gen.r -= q;
                  quote += q;
                  left -= d;
                  base += d;
                  ++work;
                  ++legs;
                  if (!canBuy(top.gen.r, top.price))
                     closeTop(top, market, bookSide);
                  else
                     top.dirty = true;
               }
            }
            if (top.loaded && top.have && top.dirty)
            {
               put(bookKey(market, bookSide, top.price), top.gen);
               H::levelChanged(market, bookSide, top.price, top.gen, true);
            }

            // What the legs did to the taker's two balances
            std::uint64_t newBase, newQuote;
            if (buy)
            {
               newBase  = add(haveBase, base);
               newQuote = haveQuote - static_cast<std::uint64_t>(quote + fees);
            }
            else
            {
               newBase  = haveBase - (base + static_cast<std::uint64_t>(fees));
               newQuote = add(haveQuote, quote);
            }

            // The remainder rests at the limit, if it may
            std::uint64_t order = 0;
            if (rest && hasLimit && left != 0 && work < maxLegs)
            {
               if (buy)
               {
                  const u128 offer = quoteCeil(left, limit);
                  if (offer <= u64Max)
                     order = placeAt(sender, market, mk, sideBid, limit,
                                     static_cast<std::uint64_t>(offer), newQuote, true);
               }
               else
                  order = placeAt(sender, market, mk, sideAsk, limit, left, newBase, true);
            }
            if (legs == 0 && order == 0)
               H::fail("nothing done");

            TakeOut out{base, static_cast<std::uint64_t>(quote), static_cast<std::uint64_t>(fees),
                        order};
            if (legs != 0)
            {
               put(marketKey(market), mk);
               H::poolChanged(market, mk);
            }
            settle(sender, mk.base, haveBase, newBase);
            settle(sender, mk.quote, haveQuote, newQuote);
            const ActivityRec a{sender,    market,    ActivityKind::take, 0, 0, out.base,
                                out.quote, out.fee, order};
            if (legs != 0)
            {
               const TradedRec t{market, side, out.base, out.quote, out.fee, poolBase, legs};
               H::activity(a, &t);
            }
            else
               H::activity(a, nullptr);
            return out;
         }
      };
   }  // namespace TradeNs
}  // namespace UserService
