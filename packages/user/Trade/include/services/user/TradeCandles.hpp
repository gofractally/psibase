#pragma once

// Candles (amendment 11 of the standard): what the index service keeps of a
// market's trades for the charts, and the one rule by which a trade enters
// a candle. The index service applies it as it takes each trade record; a
// page applies the same rule to each `traded` event it sees, so the chart
// moves without asking again.
//
// Four series a market: candles of 60, 300, 3,600 and 86,400 seconds. A
// candle is the trades whose block's time, in whole seconds, lies in the
// `interval` seconds from its `start` (a multiple of the interval). A candle
// with no trade does not exist.
//
// A trade's price is the rational quote / base of its `traded` record (the
// whole take). Two prices are compared by cross-multiplication in 128 bits,
// never by division. Open, high, low and close are each the (quote, base)
// pair of the trade that set it; on equal prices the earlier trade keeps
// high and low. The two volumes and the count hold at their maximum.
//
// The index service's rows, one for each (market, series, start), updated in
// place, the newest first:
//
//   candles   [3][market 4][series 1][~start 4]      the candle record
//
// (`series`: 0 to 3, the place of the interval in the list above; `~`: every
// bit inverted; big-endian, as the other keys of TradeWire.hpp.)

#include <services/user/TradeWire.hpp>

#include <cstdint>
#include <cstring>

namespace UserService
{
   namespace TradeNs
   {
      /// One candle, as the rule has it (the record `Candle` of Trade.hpp)
      struct CandleRec
      {
         std::uint32_t start       = 0;  // seconds since 1970
         std::uint64_t openQuote   = 0;
         std::uint64_t openBase    = 0;
         std::uint64_t highQuote   = 0;
         std::uint64_t highBase    = 0;
         std::uint64_t lowQuote    = 0;
         std::uint64_t lowBase     = 0;
         std::uint64_t closeQuote  = 0;
         std::uint64_t closeBase   = 0;
         std::uint64_t volumeBase  = 0;
         std::uint64_t volumeQuote = 0;
         std::uint32_t trades      = 0;
      };

      namespace Candles
      {
         inline constexpr std::uint32_t series            = 4;
         inline constexpr std::uint32_t intervals[series] = {60, 300, 3'600, 86'400};

         /// The series of an interval; `series` when it is none of the four
         constexpr std::uint32_t seriesOf(std::uint32_t interval)
         {
            std::uint32_t s = 0;
            while (s < series && intervals[s] != interval)
               ++s;
            return s;
         }

         /// Where the candle begins that a block of this time is in. The
         /// time is the block's, in microseconds since 1970, as the node
         /// gives it to an index service.
         constexpr std::uint32_t startOf(std::int64_t blockTime, std::uint32_t interval)
         {
            const std::uint64_t seconds =
                blockTime > 0 ? static_cast<std::uint64_t>(blockTime) / 1'000'000 : 0;
            return static_cast<std::uint32_t>(seconds / interval * interval);
         }

         /// The price quote / base is above the price otherQuote / otherBase:
         /// exactly, the two products in 128 bits
         constexpr bool above(std::uint64_t quote,
                              std::uint64_t base,
                              std::uint64_t otherQuote,
                              std::uint64_t otherBase)
         {
            return u128{quote} * otherBase > u128{otherQuote} * base;
         }

         constexpr std::uint64_t held(std::uint64_t sum, std::uint64_t more)
         {
            return more > ~std::uint64_t{0} - sum ? ~std::uint64_t{0} : sum + more;
         }

         /// A candle of its first trade
         constexpr CandleRec opened(std::uint32_t start, std::uint64_t base, std::uint64_t quote)
         {
            return CandleRec{start, quote, base,  quote, base, quote,
                             base,  quote, base, base,  quote, 1};
         }

         /// A later trade of the candle. Trades come in the order of their
         /// blocks and, within a block, in the order they were made.
         constexpr void fold(CandleRec& c, std::uint64_t base, std::uint64_t quote)
         {
            if (above(quote, base, c.highQuote, c.highBase))
            {
               c.highQuote = quote;
               c.highBase  = base;
            }
            if (above(c.lowQuote, c.lowBase, quote, base))
            {
               c.lowQuote = quote;
               c.lowBase  = base;
            }
            c.closeQuote  = quote;
            c.closeBase   = base;
            c.volumeBase  = held(c.volumeBase, base);
            c.volumeQuote = held(c.volumeQuote, quote);
            if (c.trades != ~std::uint32_t{0})
               ++c.trades;
         }
      }  // namespace Candles

      namespace Wire
      {
         /// The packed record of a candle: a byte, the size of what
         /// follows, then the members in order
         inline constexpr std::uint32_t candleSize = 1 + 88;

         inline char* candle(char* p, const CandleRec& c)
         {
            p = put<std::uint8_t>(p, candleSize - 1);
            p = put(p, c.start);
            p = put(p, c.openQuote);
            p = put(p, c.openBase);
            p = put(p, c.highQuote);
            p = put(p, c.highBase);
            p = put(p, c.lowQuote);
            p = put(p, c.lowBase);
            p = put(p, c.closeQuote);
            p = put(p, c.closeBase);
            p = put(p, c.volumeBase);
            p = put(p, c.volumeQuote);
            return put(p, c.trades);
         }
         inline bool readCandle(const char* p, std::uint32_t size, CandleRec& c)
         {
            if (size != candleSize || static_cast<std::uint8_t>(*p) != candleSize - 1)
               return false;
            ++p;
            c.start       = take<std::uint32_t>(p);
            c.openQuote   = take<std::uint64_t>(p);
            c.openBase    = take<std::uint64_t>(p);
            c.highQuote   = take<std::uint64_t>(p);
            c.highBase    = take<std::uint64_t>(p);
            c.lowQuote    = take<std::uint64_t>(p);
            c.lowBase     = take<std::uint64_t>(p);
            c.closeQuote  = take<std::uint64_t>(p);
            c.closeBase   = take<std::uint64_t>(p);
            c.volumeBase  = take<std::uint64_t>(p);
            c.volumeQuote = take<std::uint64_t>(p);
            c.trades      = take<std::uint32_t>(p);
            return true;
         }

         /// Where a packed trade record has its base and its quote
         inline constexpr std::uint32_t tradedBaseAt  = 1 + 4 + 1;
         inline constexpr std::uint32_t tradedQuoteAt = tradedBaseAt + 8;
      }  // namespace Wire

      namespace Index
      {
         inline constexpr std::uint8_t candles = 3;
         /// The block's time in the action the node gives the index service
         /// (TradeWire.hpp, "the action ... as it is packed"): microseconds
         /// since 1970, 8 bytes
         inline constexpr std::uint32_t blockTimeAt = argsAt + 36;

         inline Key candlesPrefix(std::uint32_t market, std::uint32_t series)
         {
            return Key{candles}.u32(market).u8(static_cast<std::uint8_t>(series));
         }
         inline Key candleKey(std::uint32_t market, std::uint32_t series, std::uint32_t start)
         {
            return candlesPrefix(market, series).u32(~start);
         }
      }  // namespace Index
   }  // namespace TradeNs
}  // namespace UserService
