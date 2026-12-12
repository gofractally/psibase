#pragma once

// The bytes `trade` writes outside its own rows: the data of its eight
// events, the envelope the platform wants around an event, and the value of
// the request to its index service. Each is the packing (pssz) of a record
// of fixed size, so it is written straight into a buffer on the stack: no
// allocation and no generic encoder on the chain's thread. The tests hold
// every one of these to what the platform's encoder writes for the reflected
// record of the same name (Trade.hpp, psibase/UiEvent.hpp).
//
// A packed record of fixed-size members is one byte, the size of what
// follows, and then the members in order, little-endian.

#include <services/user/TradeCore.hpp>

#include <cstdint>
#include <cstring>

namespace UserService
{
   namespace TradeNs
   {
      namespace Wire
      {
         inline constexpr std::uint32_t marketCreatedSize    = 1 + 12;
         inline constexpr std::uint32_t poolChangedSize      = 1 + 44;
         inline constexpr std::uint32_t levelChangedSize     = 1 + 53;
         inline constexpr std::uint32_t balanceChangedSize   = 1 + 20;
         inline constexpr std::uint32_t orderChangedSize     = 1 + 69;
         inline constexpr std::uint32_t poolShareChangedSize = 1 + 20;
         inline constexpr std::uint32_t tradedSize           = 1 + 41;
         inline constexpr std::uint32_t activitySize         = 1 + 57;
         inline constexpr std::uint32_t largestData          = orderChangedSize;

         /// What stands before an event's data, for one reader and for
         /// everybody: the event's header and two offsets, the audience, the
         /// body's header, the service (the node writes it), the event's
         /// type and the offset of the data
         inline constexpr std::uint32_t personalEnvelope = 6 + 13 + 20;
         inline constexpr std::uint32_t publicEnvelope   = 6 + 33 + 20;

         template <typename T>
         inline char* put(char* p, T v)
         {
            std::memcpy(p, &v, sizeof(T));
            return p + sizeof(T);
         }
         template <typename T>
         inline T take(const char*& p)
         {
            T v;
            std::memcpy(&v, p, sizeof(T));
            p += sizeof(T);
            return v;
         }

         inline char* body(char* p, unsigned bit)
         {
            p = put<std::uint16_t>(p, 18);
            p = put<std::uint64_t>(p, 0);
            p = put<std::uint64_t>(p, std::uint64_t{1} << bit);
            return put<std::uint16_t>(p, 18);
         }
         /// Writes the envelope of an event for one account; the data
         /// follows at the pointer returned
         inline char* personal(char* p, std::uint64_t account, unsigned bit)
         {
            p = put<std::uint16_t>(p, 4);
            p = put<std::uint16_t>(p, 4);
            p = put<std::uint16_t>(p, 4 + 13);
            p = put<std::uint8_t>(p, 0);
            p = put<std::uint16_t>(p, 2);
            p = put<std::uint16_t>(p, 2);
            p = put<std::uint64_t>(p, account);
            return body(p, bit);
         }
         /// ... and of an event for everybody
         inline char* everyone(char* p, unsigned bit)
         {
            p = put<std::uint16_t>(p, 4);
            p = put<std::uint16_t>(p, 4);
            p = put<std::uint16_t>(p, 4 + 33);
            p = put<std::uint8_t>(p, 1);
            std::memset(p, 0, 32);
            return body(p + 32, bit);
         }

         inline char* marketCreated(char* p, std::uint32_t market, std::uint32_t base, std::uint32_t quote)
         {
            p = put<std::uint8_t>(p, marketCreatedSize - 1);
            p = put(p, market);
            p = put(p, base);
            return put(p, quote);
         }
         inline char* poolChanged(char* p, std::uint32_t market, const MarketRow& mk)
         {
            p = put<std::uint8_t>(p, poolChangedSize - 1);
            p = put(p, market);
            p = put(p, mk.x);
            p = put(p, mk.y);
            p = put(p, mk.t);
            p = put(p, mk.fx);
            return put(p, mk.fy);
         }
         inline char* levelChanged(char*         p,
                                   std::uint32_t market,
                                   std::uint8_t  side,
                                   std::uint32_t price,
                                   const GenRow& gen,
                                   bool          open)
         {
            p = put<std::uint8_t>(p, levelChangedSize - 1);
            p = put(p, market);
            p = put(p, side);
            p = put(p, static_cast<std::uint16_t>(priceM(price)));
            p = put(p, static_cast<std::int8_t>(priceX(price)));
            p = put(p, gen.g);
            p = put(p, gen.r);
            p = put(p, gen.s);
            p = put(p, gen.acc);
            return put<std::uint8_t>(p, open);
         }
         inline char* balanceChanged(char* p, std::uint64_t account, std::uint32_t token, std::uint64_t amount)
         {
            p = put<std::uint8_t>(p, balanceChangedSize - 1);
            p = put(p, account);
            p = put(p, token);
            return put(p, amount);
         }
         inline char* orderChanged(char*           p,
                                   std::uint64_t   id,
                                   const OrderRow& o,
                                   std::uint64_t   taken,
                                   bool            open)
         {
            p = put<std::uint8_t>(p, orderChangedSize - 1);
            p = put(p, o.owner);
            p = put(p, id);
            p = put(p, o.market);
            p = put(p, o.side());
            p = put(p, static_cast<std::uint16_t>(priceM(o.price())));
            p = put(p, static_cast<std::int8_t>(priceX(o.price())));
            p = put(p, o.g);
            p = put(p, o.s);
            p = put(p, o.acc0);
            p = put(p, taken);
            return put<std::uint8_t>(p, open);
         }
         inline char* poolShareChanged(char* p, std::uint64_t account, std::uint32_t market, std::uint64_t shares)
         {
            p = put<std::uint8_t>(p, poolShareChangedSize - 1);
            p = put(p, account);
            p = put(p, market);
            return put(p, shares);
         }
         inline char* traded(char* p, const TradedRec& t)
         {
            p = put<std::uint8_t>(p, tradedSize - 1);
            p = put(p, t.market);
            p = put(p, t.side);
            p = put(p, t.base);
            p = put(p, t.quote);
            p = put(p, t.fee);
            p = put(p, t.poolBase);
            return put(p, t.legs);
         }
         inline char* activity(char* p, const ActivityRec& a)
         {
            p = put<std::uint8_t>(p, activitySize - 1);
            p = put(p, a.account);
            p = put(p, a.market);
            p = put(p, a.kind);
            p = put(p, a.token);
            p = put(p, a.amount);
            p = put(p, a.base);
            p = put(p, a.quote);
            p = put(p, a.fee);
            return put(p, a.order);
         }

         /// The two records as the index service keeps them and the query
         /// service reads them back
         inline bool readTraded(const char* p, std::uint32_t size, TradedRec& t)
         {
            if (size != tradedSize || static_cast<std::uint8_t>(*p) != tradedSize - 1)
               return false;
            ++p;
            t.market   = take<std::uint32_t>(p);
            t.side     = take<std::uint8_t>(p);
            t.base     = take<std::uint64_t>(p);
            t.quote    = take<std::uint64_t>(p);
            t.fee      = take<std::uint64_t>(p);
            t.poolBase = take<std::uint64_t>(p);
            t.legs     = take<std::uint32_t>(p);
            return true;
         }
         inline bool readActivity(const char* p, std::uint32_t size, ActivityRec& a)
         {
            if (size != activitySize || static_cast<std::uint8_t>(*p) != activitySize - 1)
               return false;
            ++p;
            a.account = take<std::uint64_t>(p);
            a.market  = take<std::uint32_t>(p);
            a.kind    = take<std::uint8_t>(p);
            a.token   = take<std::uint32_t>(p);
            a.amount  = take<std::uint64_t>(p);
            a.base    = take<std::uint64_t>(p);
            a.quote   = take<std::uint64_t>(p);
            a.fee     = take<std::uint64_t>(p);
            a.order   = take<std::uint64_t>(p);
            return true;
         }
      }  // namespace Wire

      // ── the index service ───────────────────────────────────────────────
      //
      // `trade` makes ONE index request for every action that succeeds: its
      // key is empty and its value is the activity record and, for a take
      // that traded, the trade record after it (58 or 100 bytes). The index
      // service (`trade+2`, on index thread 2) writes each under a key that
      // puts the newest first:
      //
      //   history   [1][account 8][market 4][~block 4][~request 4]   the activity record
      //   trades    [2][market 4][~block 4][~request 4]              the trade record
      //
      // (`~`: every bit inverted; all big-endian; `request` is the number
      // the node gives the request in its block.) A trade also enters four
      // candles, rows [3]... of TradeCandles.hpp. The rows are under the
      // index service's own account in the thread's database, which is the
      // platform's rule for who may read them: the query service, `trade+1`.
      namespace Index
      {
         inline constexpr std::uint32_t thread = 2;
         /// The database of that index thread
         inline constexpr std::uint32_t database = 16 + thread;
         inline constexpr std::uint8_t  history  = 1;
         inline constexpr std::uint8_t  trades   = 2;
         /// What a request may use on the index thread, stated with every
         /// request: for an activity alone, and for one with a trade. It is
         /// what the first request of a block needs, which also opens the
         /// rows, and a little more (measured by the test "what an index
         /// request needs", which holds these two to it). A trade's is the
         /// trade's row and its four candles, each read and written: the
         /// most where all four are there already.
         inline constexpr std::uint64_t gas          = 9'600;
         inline constexpr std::uint64_t gasWithTrade = 63'900;

         inline constexpr std::uint32_t requestSize      = Wire::activitySize;
         inline constexpr std::uint32_t requestWithTrade = Wire::activitySize + Wire::tradedSize;

         // The action the node gives the index service, as it is packed: 4
         // bytes, sender, service, method, the place of the arguments; then
         // the arguments: 4 bytes, emitter, the places of key and value,
         // eventNum, gas, blockNum, blockTime; then the key and the value,
         // which has one byte before it that says it is there.
         inline constexpr std::uint32_t methodAt   = 20;
         inline constexpr std::uint32_t argsAt     = 32;
         inline constexpr std::uint32_t emitterAt  = argsAt + 4;
         inline constexpr std::uint32_t valueOffAt = argsAt + 16;
         inline constexpr std::uint32_t eventNumAt = argsAt + 20;
         inline constexpr std::uint32_t blockNumAt = argsAt + 32;
         inline constexpr std::uint32_t fixedEnd   = argsAt + 44;

         inline Key historyPrefix(std::uint64_t account, std::uint32_t market)
         {
            return Key{history}.u64(account).u32(market);
         }
         inline Key historyKey(std::uint64_t account,
                               std::uint32_t market,
                               std::uint32_t block,
                               std::uint32_t request)
         {
            return historyPrefix(account, market).u32(~block).u32(~request);
         }
         inline Key tradesPrefix(std::uint32_t market)
         {
            return Key{trades}.u32(market);
         }
         inline Key tradesKey(std::uint32_t market, std::uint32_t block, std::uint32_t request)
         {
            return tradesPrefix(market).u32(~block).u32(~request);
         }
      }  // namespace Index
   }  // namespace TradeNs
}  // namespace UserService
