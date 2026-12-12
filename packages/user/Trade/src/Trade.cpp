// `trade`, the action service: the rules are in TradeCore.hpp, written against
// a host; this file is the host the chain is. A row is read into the stack
// and written from it, an event is packed into a buffer on the stack and
// emitted with one host call, and what `trades` and `history` are answered
// from leaves the chain's thread as one index request an action.

#include <psibase/api.hpp>
#include <psibase/dispatch.hpp>
#include <services/user/Tokens.hpp>
#include <services/user/Trade.hpp>
#include <services/user/TradeChain.hpp>
#include <services/user/TradeCore.hpp>
#include <services/user/TradeWire.hpp>

using namespace psibase;
using namespace UserService;
using namespace UserService::TradeNs;

namespace
{
   constexpr std::uint32_t none = ~std::uint32_t{0};

   // The service's rows, opened once an action. The service is not entered
   // again while an action runs (the dispatcher refuses it), so one is enough.
   KvHandle db = KvHandle::invalid;

   const char* chars(const std::uint8_t* key)
   {
      return reinterpret_cast<const char*>(key);
   }

   struct Chain
   {
      static std::uint32_t get(const std::uint8_t* key, std::uint32_t n, void* out, std::uint32_t cap)
      {
         const auto size = raw::kvGet(db, chars(key), n);
         if (size != none && size != 0)
            raw::getResult(static_cast<char*>(out), cap, 0);
         return size;
      }
      static void put(const std::uint8_t* key, std::uint32_t n, const void* value, std::uint32_t size)
      {
         raw::kvPut(db, chars(key), n, static_cast<const char*>(value), size);
      }
      static void del(const std::uint8_t* key, std::uint32_t n) { raw::kvRemove(db, chars(key), n); }
      static bool first(const std::uint8_t* key,
                        std::uint32_t       n,
                        std::uint32_t       match,
                        std::uint8_t*       keyOut,
                        std::uint32_t       keyCap,
                        void*               out,
                        std::uint32_t       cap)
      {
         if (raw::kvGreaterEqual(db, chars(key), n, match) == none)
            return false;
         raw::getResult(static_cast<char*>(out), cap, 0);
         raw::getKey(reinterpret_cast<char*>(keyOut), keyCap);
         return true;
      }
      static bool last(const std::uint8_t* prefix, std::uint32_t n, void* out, std::uint32_t cap)
      {
         if (raw::kvMax(db, chars(prefix), n) == none)
            return false;
         raw::getResult(static_cast<char*>(out), cap, 0);
         return true;
      }

      [[noreturn]] static void fail(const char* text) { abortMessage(text); }

      // The token service. An account sets an amount aside for the service
      // at {account, trade, 16}; `deposit` takes it from there to the
      // service's own balance, where everything on its books is held.
      static void takeIn(std::uint64_t account, std::uint32_t token, std::uint64_t amount)
      {
         // The service holds only a token it has accepted: once a token
         const Key known = tokenKey(token);
         if (raw::kvGet(db, chars(known.b), known.n) == none)
         {
            to<Tokens>().accept(token);
            raw::kvPut(db, chars(known.b), known.n, nullptr, 0);
         }
         to<Tokens>().transfer(
             token, TokensAddress::held(AccountNumber{account}, Trade::service, Trade::setAside),
             TokensAddress::own(Trade::service), Quantity{amount}, Memo{}, std::vector<std::uint8_t>{},
             std::uint8_t{0}, std::uint8_t{0});
      }
      static void payOut(std::uint64_t account, std::uint32_t token, std::uint64_t amount)
      {
         to<Tokens>().transfer(token, TokensAddress::own(Trade::service),
                               TokensAddress::own(AccountNumber{account}), Quantity{amount}, Memo{},
                               std::vector<std::uint8_t>{}, std::uint8_t{0}, std::uint8_t{0});
      }

      // The events
      static void emit(const char* event, const char* end)
      {
         raw::emitEvent(static_cast<std::uint32_t>(EventKind::ui), event,
                        static_cast<std::uint32_t>(end - event));
      }
      static void marketCreated(std::uint32_t market, std::uint32_t base, std::uint32_t quote)
      {
         char buf[Wire::publicEnvelope + Wire::marketCreatedSize];
         emit(buf, Wire::marketCreated(Wire::everyone(buf, EventBit::marketCreated), market, base, quote));
      }
      static void poolChanged(std::uint32_t market, const MarketRow& mk)
      {
         char buf[Wire::publicEnvelope + Wire::poolChangedSize];
         emit(buf, Wire::poolChanged(Wire::everyone(buf, EventBit::poolChanged), market, mk));
      }
      static void levelChanged(std::uint32_t market,
                               std::uint8_t  side,
                               std::uint32_t price,
                               const GenRow& gen,
                               bool          open)
      {
         char buf[Wire::publicEnvelope + Wire::levelChangedSize];
         emit(buf, Wire::levelChanged(Wire::everyone(buf, EventBit::levelChanged), market, side, price,
                                      gen, open));
      }
      static void balanceChanged(std::uint64_t account, std::uint32_t token, std::uint64_t amount)
      {
         char buf[Wire::personalEnvelope + Wire::balanceChangedSize];
         emit(buf, Wire::balanceChanged(Wire::personal(buf, account, EventBit::balanceChanged), account,
                                        token, amount));
      }
      static void orderChanged(std::uint64_t id, const OrderRow& o, std::uint64_t taken, bool open)
      {
         char buf[Wire::personalEnvelope + Wire::orderChangedSize];
         emit(buf, Wire::orderChanged(Wire::personal(buf, o.owner, EventBit::orderChanged), id, o,
                                      taken, open));
      }
      static void poolShareChanged(std::uint64_t account, std::uint32_t market, std::uint64_t shares)
      {
         char buf[Wire::personalEnvelope + Wire::poolShareChangedSize];
         emit(buf, Wire::poolShareChanged(Wire::personal(buf, account, EventBit::poolShareChanged),
                                          account, market, shares));
      }
      /// The end of every action that succeeds: the account's activity, the
      /// trade if there was one, and the one request that hands both to the
      /// index service
      static void activity(const ActivityRec& a, const TradedRec* t)
      {
         char  request[Index::requestWithTrade];
         char* end = Wire::activity(request, a);
         if (t)
         {
            char buf[Wire::publicEnvelope + Wire::tradedSize];
            emit(buf, Wire::traded(Wire::everyone(buf, EventBit::traded), *t));
            end = Wire::traded(end, *t);
         }
         char  buf[Wire::personalEnvelope + Wire::activitySize];
         char* data = Wire::personal(buf, a.account, EventBit::activity);
         std::memcpy(data, request, Wire::activitySize);
         emit(buf, data + Wire::activitySize);
         raw::indexEvent(t ? Index::gasWithTrade : Index::gas, Index::thread,
                         Trade::indexService.value, nullptr, 0, request,
                         static_cast<std::uint32_t>(end - request), 0);
      }
   };
   using Rules = Core<Chain>;

   /// Opens the service's rows for the action that is running
   struct Open
   {
      Open()
      {
         db = Rows::open(Trade::service.value, Rows::serviceDb, Rows::readWrite, Trade::service.value);
      }
      ~Open()
      {
         raw::kvClose(db);
         db = KvHandle::invalid;
      }
   };
}  // namespace

void Trade::deposit(std::uint32_t token, std::uint64_t amount)
{
   Open rows;
   Rules::deposit(getSender().value, token, amount);
}
void Trade::withdraw(std::uint32_t token, std::uint64_t amount)
{
   Open rows;
   Rules::withdraw(getSender().value, token, amount);
}
std::uint32_t Trade::create(std::uint32_t base, std::uint32_t quote, std::uint64_t x0, std::uint64_t y0)
{
   Open rows;
   return Rules::create(getSender().value, base, quote, x0, y0);
}
void Trade::join(std::uint32_t market, std::uint64_t shares)
{
   Open rows;
   Rules::join(getSender().value, market, shares);
}
void Trade::leave(std::uint32_t market, std::uint64_t shares)
{
   Open rows;
   Rules::leave(getSender().value, market, shares);
}
std::uint64_t Trade::place(std::uint32_t market,
                           std::uint8_t  side,
                           std::uint16_t m,
                           std::int8_t   x,
                           std::uint64_t amount)
{
   Open rows;
   return Rules::place(getSender().value, market, side, m, x, amount);
}
void Trade::cancel(std::uint64_t order)
{
   Open rows;
   Rules::settleOrder(getSender().value, order, true);
}
void Trade::claim(std::uint64_t order)
{
   Open rows;
   Rules::settleOrder(getSender().value, order, false);
}
TakeResult Trade::take(std::uint32_t        market,
                       std::uint8_t         side,
                       std::uint64_t        amount,
                       std::optional<Price> limit,
                       bool                 rest)
{
   Open       rows;
   const auto out = Rules::take(getSender().value, market, side, amount, limit.has_value(),
                                limit ? limit->m : 0, limit ? limit->x : 0, rest);
   return TakeResult{out.base, out.quote, out.fee, out.order};
}

PSIBASE_DISPATCH(UserService::TradeNs::Trade)
