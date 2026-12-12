// `trade`, the action service: the rules are in TradeCore.hpp, written against
// a host; this file is the host the chain is. A row is read into the stack
// and written from it, an event is packed into a buffer on the stack and
// emitted with one host call, and what `trades` and `history` are answered
// from leaves the chain's thread as one index request an action.
//
// The service has its own entry point (`called`, at the end of this file):
// it reads the action where the node put it and calls the rule.

#ifdef PSIBASE_GENERATE_SCHEMA

// What the service looks like to a schema: the class of Trade.hpp.
#include <psibase/dispatch.hpp>
#include <services/user/Trade.hpp>

PSIBASE_DISPATCH(UserService::TradeNs::Trade)

#else

#include <psibase/api.hpp>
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
   // again while an action runs (`called` refuses it), so one is enough.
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
         constexpr std::uint64_t self = Trade::service.value;
         // The service holds only a token it has accepted: once a token
         const Key known = tokenKey(token);
         if (raw::kvGet(db, chars(known.b), known.n) == none)
         {
            char accept[TokenCall::acceptSize];
            TokenCall::acceptAction(accept, self, token);
            callOrAbort(accept, sizeof(accept), CallFlags::none);
            raw::kvPut(db, chars(known.b), known.n, nullptr, 0);
         }
         char transfer[TokenCall::transferSize];
         TokenCall::transferAction(transfer, self, token, {account, self, Trade::setAside},
                                   {self, self, 0}, amount);
         callOrAbort(transfer, sizeof(transfer), CallFlags::none);
      }
      static void payOut(std::uint64_t account, std::uint32_t token, std::uint64_t amount)
      {
         constexpr std::uint64_t self = Trade::service.value;
         char                    transfer[TokenCall::transferSize];
         TokenCall::transferAction(transfer, self, token, {self, self, 0}, {account, account, 0},
                                   amount);
         callOrAbort(transfer, sizeof(transfer), CallFlags::none);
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

   // ── the entry point ───────────────────────────────────────────────────
   //
   // The node hands the service the action as it packs it: 4 bytes, sender,
   // service, method, the place of the arguments (32 bytes in all), then the
   // arguments. The arguments of every action of `trade` are a packed record
   // of fixed-size members: one byte, the size of what follows, then the
   // members in order. `take` alone has a member that may be absent, its
   // limit: there a byte says where the limit is, which is the record's end
   // whether a limit follows there or not.
   //
   // They are read where they lie. The SDK's dispatcher does the same with
   // its generic decoder, a table of methods and the allocator they need:
   // some 33,000 bytes of wasm that an action of `trade` does not use. What
   // is accepted here is the packing the platform's encoders write and
   // nothing else.

   template <typename T>
   T at(const char* p)
   {
      T v;
      std::memcpy(&v, p, sizeof(T));
      return v;
   }
   constexpr std::uint64_t method(std::string_view name)
   {
      return MethodNumber{name}.value;
   }
   bool running = false;
}  // namespace

extern "C" void called(AccountNumber, AccountNumber sender)
{
   if (running)
      abortMessage("Cannot reenter service");
   running = true;

   constexpr std::uint32_t argsAt = 32;
   // (the longest arguments are those of `create`: 25 bytes)
   char                action[argsAt + 32];
   const std::uint32_t size = raw::getCurrentAction();
   raw::getResult(action, sizeof(action), 0);
   if (size < argsAt || at<std::uint32_t>(action) != 28 || at<std::uint32_t>(action + 28) != 28)
      abortMessage("not an action");
   const char*         a   = action + argsAt;
   const std::uint32_t n   = size - argsAt;
   const std::uint64_t who = sender.value;
   // Whether the arguments are `fixed` bytes after their one byte of size
   const auto fixed = [&](std::uint32_t bytes) { return n == bytes + 1 && a[0] == bytes; };
#define TRADE_ARGS(ok, name) \
   if (!(ok))                \
      abortMessage("invalid argument encoding for " name)

   db = Rows::open(Trade::service.value, Rows::serviceDb, Rows::readWrite, Trade::service.value);
   switch (at<std::uint64_t>(action + 20))
   {
      case method("deposit"):
         TRADE_ARGS(fixed(12), "deposit");
         Rules::deposit(who, at<std::uint32_t>(a + 1), at<std::uint64_t>(a + 5));
         break;
      case method("withdraw"):
         TRADE_ARGS(fixed(12), "withdraw");
         Rules::withdraw(who, at<std::uint32_t>(a + 1), at<std::uint64_t>(a + 5));
         break;
      case method("create"):
      {
         TRADE_ARGS(fixed(24), "create");
         const std::uint32_t id =
             Rules::create(who, at<std::uint32_t>(a + 1), at<std::uint32_t>(a + 5),
                           at<std::uint64_t>(a + 9), at<std::uint64_t>(a + 17));
         raw::setRetval(reinterpret_cast<const char*>(&id), sizeof(id));
         break;
      }
      case method("join"):
         TRADE_ARGS(fixed(12), "join");
         Rules::join(who, at<std::uint32_t>(a + 1), at<std::uint64_t>(a + 5));
         break;
      case method("leave"):
         TRADE_ARGS(fixed(12), "leave");
         Rules::leave(who, at<std::uint32_t>(a + 1), at<std::uint64_t>(a + 5));
         break;
      case method("place"):
      {
         TRADE_ARGS(fixed(16), "place");
         const std::uint64_t id =
             Rules::place(who, at<std::uint32_t>(a + 1), at<std::uint8_t>(a + 5),
                          at<std::uint16_t>(a + 6), at<std::int8_t>(a + 8), at<std::uint64_t>(a + 9));
         raw::setRetval(reinterpret_cast<const char*>(&id), sizeof(id));
         break;
      }
      case method("cancel"):
         TRADE_ARGS(fixed(8), "cancel");
         Rules::settleOrder(who, at<std::uint64_t>(a + 1), true);
         break;
      case method("claim"):
         TRADE_ARGS(fixed(8), "claim");
         Rules::settleOrder(who, at<std::uint64_t>(a + 1), false);
         break;
      case method("take"):
      {
         // market, side, amount, where the limit is, rest: 15 bytes; then
         // the limit if there is one: a byte, 3, and m and x
         const bool hasLimit = n == 20;
         TRADE_ARGS((n == 16 || n == 20) && a[0] == 15 && a[14] == 15 &&
                        at<std::uint8_t>(a + 15) <= 1 && (!hasLimit || a[16] == 3),
                    "take");
         const TakeOut out = Rules::take(who, at<std::uint32_t>(a + 1), at<std::uint8_t>(a + 5),
                                         at<std::uint64_t>(a + 6), hasLimit,
                                         hasLimit ? at<std::uint16_t>(a + 17) : 0,
                                         hasLimit ? at<std::int8_t>(a + 19) : 0, a[15] != 0);
         // TakeResult: four members of 8 bytes
         char  result[1 + 32];
         char* p = Wire::put<std::uint8_t>(result, 32);
         p       = Wire::put(p, out.base);
         p       = Wire::put(p, out.quote);
         p       = Wire::put(p, out.fee);
         Wire::put(p, out.order);
         raw::setRetval(result, sizeof(result));
         break;
      }
      default:
         abortMessage("unknown service action");
   }
#undef TRADE_ARGS
   raw::kvClose(db);
   db      = KvHandle::invalid;
   running = false;
}

extern "C" void start(AccountNumber) {}

#endif
