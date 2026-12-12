// `trade+2`, the index service of `trade`: it runs on index thread 2, off
// the chain's thread, and keeps what the queries `trades` and `history`
// answer from. The node gives it one action, `index`, for every request
// `trade` made (TradeWire.hpp, "the index service"): the account's activity
// and, for a take that traded, the trade. Each is stored as it came, the
// packed record, under a key that puts the newest first. A trade also enters
// the candle of its block's time in each of the four series the query
// `candles` answers from (TradeCandles.hpp): one row a candle, read, brought
// up to date and written back.
//
// It is an ordinary service: no flag, no privilege. Anybody may make a
// request that names it, so it looks at who made the request and keeps
// nothing that `trade` did not ask for.
//
// One instance serves all the requests of a block, so the rows are opened
// once and the handle kept. The entry point reads the action where it lies:
// no allocation, no generic decoder, a few hundred operators a request.

#include <psibase/AccountNumber.hpp>
#include <psibase/api.hpp>
#include <services/user/TradeCandles.hpp>
#include <services/user/TradeChain.hpp>
#include <services/user/TradeWire.hpp>

#ifdef PSIBASE_GENERATE_SCHEMA

// What the service looks like to a schema: the one action the node sends.
#include <psibase/Service.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/time.hpp>

namespace UserService
{
   namespace TradeNs
   {
      struct TradeIndex : psibase::Service
      {
         static constexpr auto service = psibase::AccountNumber("trade+2");
         void                  index(psibase::AccountNumber           emitter,
                                     std::vector<char>                key,
                                     std::optional<std::vector<char>> value,
                                     std::uint32_t                    eventNum,
                                     std::uint64_t                    gas,
                                     std::uint32_t                    blockNum,
                                     psibase::BlockTime               blockTime)
         {
         }
      };
      PSIO_REFLECT(TradeIndex, method(index, emitter, key, value, eventNum, gas, blockNum, blockTime))
      PSIBASE_REFLECT_TABLES(TradeIndex)
   }  // namespace TradeNs
}  // namespace UserService

PSIBASE_DISPATCH(UserService::TradeNs::TradeIndex)

#else

using namespace UserService::TradeNs;

namespace
{
   constexpr std::uint64_t trade       = psibase::AccountNumber{"trade"}.value;
   constexpr std::uint64_t indexMethod = psibase::MethodNumber{"index"}.value;

   psibase::KvHandle rows = psibase::KvHandle::invalid;

   template <typename T>
   T load(const char* p)
   {
      T v;
      std::memcpy(&v, p, sizeof(T));
      return v;
   }
   [[noreturn]] void fail(const char* text)
   {
      psibase::raw::abortMessage(text, static_cast<std::uint32_t>(std::strlen(text)));
   }
}  // namespace

extern "C" void called(psibase::AccountNumber receiver, psibase::AccountNumber sender)
{
   // Only the node sends this service anything
   if (sender.value != 0)
      fail("trade+2 takes no actions: it indexes for trade");
   char                action[Index::fixedEnd + 1 + Index::requestWithTrade];
   const std::uint32_t size = psibase::raw::getCurrentAction();
   if (size < Index::fixedEnd)
      fail("not an index request");
   psibase::raw::getResult(action, sizeof(action), 0);
   if (load<std::uint64_t>(action + Index::methodAt) != indexMethod)
      fail("trade+2 has one action: index");
   // A request somebody else made is not kept
   if (load<std::uint64_t>(action + Index::emitterAt) != trade)
      return;
   const std::uint32_t at = Index::argsAt + 4 + load<std::uint32_t>(action + Index::valueOffAt);
   if (at >= size || size > sizeof(action))
      fail("not a request of trade");
   if (action[at] != 1)
      return;  // a tombstone: trade sends none
   const char*         value = action + at + 1;
   const std::uint32_t n     = size - at - 1;
   ActivityRec         a;
   if ((n != Index::requestSize && n != Index::requestWithTrade) ||
       !Wire::readActivity(value, Wire::activitySize, a))
      fail("not a request of trade");
   const std::uint32_t block   = load<std::uint32_t>(action + Index::blockNumAt);
   const std::uint32_t request = load<std::uint32_t>(action + Index::eventNumAt);

   if (rows == psibase::KvHandle::invalid)
      rows = Rows::open(receiver.value, Rows::serviceDb, Rows::readWrite, receiver.value);

   const Key hk = Index::historyKey(a.account, a.market, block, request);
   psibase::raw::kvPut(rows, reinterpret_cast<const char*>(hk.b), hk.n, value, Wire::activitySize);
   if (n == Index::requestWithTrade)
   {
      const char* traded = value + Wire::activitySize;
      const Key   tk     = Index::tradesKey(a.market, block, request);
      psibase::raw::kvPut(rows, reinterpret_cast<const char*>(tk.b), tk.n, traded, Wire::tradedSize);

      // The candles the trade is in: of the block's time, which the node
      // gives with the request
      const std::uint64_t base  = load<std::uint64_t>(traded + Wire::tradedBaseAt);
      const std::uint64_t quote = load<std::uint64_t>(traded + Wire::tradedQuoteAt);
      const std::int64_t  time  = load<std::int64_t>(action + Index::blockTimeAt);
      for (std::uint32_t s = 0; s < Candles::series; ++s)
      {
         const std::uint32_t start = Candles::startOf(time, Candles::intervals[s]);
         const Key           ck    = Index::candleKey(a.market, s, start);
         const char*         key   = reinterpret_cast<const char*>(ck.b);
         char                row[Wire::candleSize];
         CandleRec           c;
         if (psibase::raw::kvGet(rows, key, ck.n) == Wire::candleSize &&
             psibase::raw::getResult(row, sizeof(row), 0) == Wire::candleSize &&
             Wire::readCandle(row, Wire::candleSize, c))
            Candles::fold(c, base, quote);
         else
            c = Candles::opened(start, base, quote);
         Wire::candle(row, c);
         psibase::raw::kvPut(rows, key, ck.n, row, Wire::candleSize);
      }
   }
}

extern "C" void start(psibase::AccountNumber) {}

#endif
