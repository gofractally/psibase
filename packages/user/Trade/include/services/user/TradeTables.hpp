#pragma once

// How `trade` stores its state: rows of fixed layout under short binary keys,
// read and written as they lie (no packing step). The action service writes
// them, the query service reads them, and nobody else may rely on any of it:
// the standard compares results, events and queries, never rows.
//
// A key is one table byte and then big-endian fields, so that rows sort the
// way they are walked. All keys are relative to the service's own prefix.
//
//   config    [1]                                the last market and order id
//   balance   [2][account 8][token 4]            u64; no row at zero
//   market    [3][market 4]                      MarketRow
//   share     [4][account 8][market 4]           u64 pool shares; no row at zero
//   book      [5][market 4][side 1][price 3]     GenRow: the level's OPEN
//             generation, only while it has something left. The price field
//             of a bid is inverted, so the first row of either side is the
//             best level, and a walk of a side is the book in order.
//   closed    [6][market 4][side 1][price 3][generation 4]
//             GenRow: a generation that is closed (or open and empty), kept
//             while orders of it exist; the newest of a level is also kept
//             while the level has no open generation, to hand on its number.
//   order     [7][order 8]                       OrderRow
//   mine      [8][account 8][market 4][order 8]  nothing: an account's orders
//             of a market, oldest first, for the query
//   token     [9][token 4]                       nothing: a token the service
//             has accepted in the token service

#include <services/user/TradeMath.hpp>

#include <cstdint>
#include <cstring>

namespace UserService
{
   namespace TradeNs
   {
      namespace Table
      {
         inline constexpr std::uint8_t config  = 1;
         inline constexpr std::uint8_t balance = 2;
         inline constexpr std::uint8_t market  = 3;
         inline constexpr std::uint8_t share   = 4;
         inline constexpr std::uint8_t book    = 5;
         inline constexpr std::uint8_t closed  = 6;
         inline constexpr std::uint8_t order   = 7;
         inline constexpr std::uint8_t mine    = 8;
         inline constexpr std::uint8_t token   = 9;
      }  // namespace Table

      struct Key
      {
         std::uint8_t  b[24];
         std::uint32_t n = 0;

         explicit Key(std::uint8_t table) { b[n++] = table; }
         Key& u8(std::uint8_t v)
         {
            b[n++] = v;
            return *this;
         }
         Key& u24(std::uint32_t v)
         {
            b[n++] = static_cast<std::uint8_t>(v >> 16);
            b[n++] = static_cast<std::uint8_t>(v >> 8);
            b[n++] = static_cast<std::uint8_t>(v);
            return *this;
         }
         Key& u32(std::uint32_t v)
         {
            b[n++] = static_cast<std::uint8_t>(v >> 24);
            return u24(v);
         }
         Key& u64(std::uint64_t v) { return u32(static_cast<std::uint32_t>(v >> 32)).u32(static_cast<std::uint32_t>(v)); }
      };

      inline std::uint32_t readU24(const std::uint8_t* p)
      {
         return (std::uint32_t{p[0]} << 16) | (std::uint32_t{p[1]} << 8) | p[2];
      }
      inline std::uint32_t readU32(const std::uint8_t* p)
      {
         return (std::uint32_t{p[0]} << 24) | readU24(p + 1);
      }
      inline std::uint64_t readU64(const std::uint8_t* p)
      {
         return (std::uint64_t{readU32(p)} << 32) | readU32(p + 4);
      }

      /// The price field of a book key: a bid's is inverted
      constexpr std::uint32_t bookPrice(std::uint8_t side, std::uint32_t price)
      {
         return side == 0 ? 0xFFFFFFu - price : price;
      }

      inline Key configKey()
      {
         return Key{Table::config};
      }
      inline Key balanceKey(std::uint64_t account, std::uint32_t token)
      {
         return Key{Table::balance}.u64(account).u32(token);
      }
      inline Key marketKey(std::uint32_t market)
      {
         return Key{Table::market}.u32(market);
      }
      inline Key shareKey(std::uint64_t account, std::uint32_t market)
      {
         return Key{Table::share}.u64(account).u32(market);
      }
      inline Key bookSideKey(std::uint32_t market, std::uint8_t side)
      {
         return Key{Table::book}.u32(market).u8(side);
      }
      inline Key bookKey(std::uint32_t market, std::uint8_t side, std::uint32_t price)
      {
         return bookSideKey(market, side).u24(bookPrice(side, price));
      }
      inline Key closedLevelKey(std::uint32_t market, std::uint8_t side, std::uint32_t price)
      {
         return Key{Table::closed}.u32(market).u8(side).u24(price);
      }
      inline Key closedKey(std::uint32_t market,
                           std::uint8_t  side,
                           std::uint32_t price,
                           std::uint32_t generation)
      {
         return closedLevelKey(market, side, price).u32(generation);
      }
      inline Key orderKey(std::uint64_t order)
      {
         return Key{Table::order}.u64(order);
      }
      inline Key mineKey(std::uint64_t account, std::uint32_t market)
      {
         return Key{Table::mine}.u64(account).u32(market);
      }
      inline Key mineKey(std::uint64_t account, std::uint32_t market, std::uint64_t order)
      {
         return mineKey(account, market).u64(order);
      }
      inline Key tokenKey(std::uint32_t token)
      {
         return Key{Table::token}.u32(token);
      }

      struct ConfigRow
      {
         std::uint64_t lastOrder  = 0;
         std::uint32_t lastMarket = 0;
         static constexpr std::uint32_t size = 12;
      };

      struct MarketRow
      {
         std::uint64_t x  = 0;  // base reserve
         std::uint64_t y  = 0;  // quote reserve
         std::uint64_t t  = 0;  // pool shares
         std::uint64_t fx = 0;  // fee pot, base
         std::uint64_t fy = 0;  // fee pot, quote
         std::uint32_t base  = 0;
         std::uint32_t quote = 0;
         static constexpr std::uint32_t size = 48;
      };

      /// A generation of a level. In the book it is the open one; in
      /// `closed`, `n` also carries the two flags below.
      struct GenRow
      {
         u128          s   = 0;  // shares
         u128          acc = 0;  // proceeds per share, scaled by 2^64
         std::uint64_t r   = 0;  // what is left of the offered asset
         std::uint32_t g   = 0;  // the generation's number
         std::uint32_t n   = 0;  // its orders (and, closed, the flags)
         static constexpr std::uint32_t size = 48;

         /// (closed) the level has no newer generation: the row stays when
         /// its last order goes, to hand on the number
         static constexpr std::uint32_t newest = 0x8000'0000u;
         /// (closed) not closed at all: open, with nothing left and no
         /// orders. The next order of the level joins it.
         static constexpr std::uint32_t empty = 0x4000'0000u;
         static constexpr std::uint32_t count = 0x3FFF'FFFFu;
      };

      struct OrderRow
      {
         u128          s     = 0;  // shares of its generation
         u128          acc0  = 0;  // the generation's proceeds per share when it joined
         std::uint64_t owner = 0;
         std::uint64_t taken = 0;  // proceeds already paid out
         std::uint32_t market   = 0;
         std::uint32_t g        = 0;
         std::uint32_t level    = 0;  // side * 2^24 + price
         std::uint32_t offered  = 0;  // the token it offers
         std::uint32_t proceeds = 0;  // the token it earns
         static constexpr std::uint32_t size = 68;

         std::uint8_t  side() const { return static_cast<std::uint8_t>(level >> 24); }
         std::uint32_t price() const { return level & 0xFFFFFFu; }
      };

      static_assert(sizeof(ConfigRow) >= ConfigRow::size);
      static_assert(sizeof(MarketRow) == MarketRow::size);
      static_assert(sizeof(GenRow) == GenRow::size);
      static_assert(sizeof(OrderRow) >= OrderRow::size);

      /// What an order has left in its generation and what it may claim
      struct OrderWorth
      {
         std::uint64_t remaining = 0;
         std::uint64_t claimable = 0;
         bool          wide      = false;  // the proceeds do not fit 64 bits
      };
      constexpr OrderWorth worth(const OrderRow& o, const GenRow& gen)
      {
         OrderWorth out;
         out.remaining            = gen.s == 0 ? 0 : shareOf(o.s, gen.r, gen.s);
         const std::uint64_t earn = earnedOf(o.s, gen.acc - o.acc0, out.wide);
         out.claimable            = earn - o.taken;
         return out;
      }
   }  // namespace TradeNs
}  // namespace UserService
