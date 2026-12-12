#pragma once

// `trade`: the trading core, stage 1 (spot): one constant-product pool and
// one limit book per market; orders at one price are pooled and filled in
// proportion. The standard is the specification of 2026-12-12 with its
// amendments; this is the C++ build of it.
//
// What is in this header is what another service, a test or a page needs:
// the actions, the two records they take and return, the events and the
// numbers on the wire. How the service stores its state is in
// TradeTables.hpp and is nobody else's business.

#include <psibase/AccountNumber.hpp>
#include <psibase/Service.hpp>
#include <psibase/UiEvent.hpp>
#include <psio/ext_int.hpp>
#include <psio/reflect.hpp>

#include <cstdint>
#include <optional>

namespace UserService
{
   namespace TradeNs
   {
      /// A price: `m * 2^x` quote atoms for one base atom, `512 <= m <= 1023`,
      /// `-64 <= x <= 64`.
      struct Price
      {
         std::uint16_t m = 0;
         std::int8_t   x = 0;
      };
      PSIO_REFLECT(Price, m, x)

      /// What a `take` did: base and quote traded (quote without the fee),
      /// the fee in the asset the taker paid, and the order its remainder
      /// rests as (0: none).
      struct TakeResult
      {
         std::uint64_t base  = 0;
         std::uint64_t quote = 0;
         std::uint64_t fee   = 0;
         std::uint64_t order = 0;
      };
      PSIO_REFLECT(TakeResult, base, quote, fee, order)

      /// `side` of `place`, of a level and of an order
      inline constexpr std::uint8_t bid = 0;
      inline constexpr std::uint8_t ask = 1;
      /// `side` of `take`, of `traded` and of a take's activity
      inline constexpr std::uint8_t buy  = 0;
      inline constexpr std::uint8_t sell = 1;

      /// `kind` of `activity`
      namespace Kind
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
      }  // namespace Kind

      /// The events, by number: the bit a subscription selects each by
      /// (psibase/UiEvent.hpp). All eight are UI events: nothing of them is
      /// stored by the platform. `traded`, `marketCreated`, `poolChanged` and
      /// `levelChanged` are public; the other four go to the one account
      /// they name.
      ///
      /// The data of an event is the packed (pssz) record below of the same
      /// name. A level's and an order's `shares`, `acc` and `acc0` are 128
      /// bits wide.
      ///
      /// What `trades` and `history` answer from is not an event: for every
      /// activity the service makes one index request to its index service
      /// (TradeIndex.hpp), which keeps the two lists on an index thread.
      namespace EventBit
      {
         inline constexpr unsigned traded           = 0;
         inline constexpr unsigned activity         = 1;
         inline constexpr unsigned marketCreated    = 2;
         inline constexpr unsigned poolChanged      = 3;
         inline constexpr unsigned levelChanged     = 4;
         inline constexpr unsigned balanceChanged   = 5;
         inline constexpr unsigned orderChanged     = 6;
         inline constexpr unsigned poolShareChanged = 7;
      }  // namespace EventBit

      using u128 = unsigned __int128;

      struct Traded
      {
         std::uint32_t market   = 0;
         std::uint8_t  side     = 0;
         std::uint64_t base     = 0;
         std::uint64_t quote    = 0;
         std::uint64_t fee      = 0;
         std::uint64_t poolBase = 0;
         std::uint32_t legs     = 0;
      };
      PSIO_REFLECT(Traded, market, side, base, quote, fee, poolBase, legs)

      struct Activity
      {
         psibase::AccountNumber account;
         std::uint32_t          market = 0;
         std::uint8_t           kind   = 0;
         std::uint32_t          token  = 0;
         std::uint64_t          amount = 0;
         std::uint64_t          base   = 0;
         std::uint64_t          quote  = 0;
         std::uint64_t          fee    = 0;
         std::uint64_t          order  = 0;
      };
      PSIO_REFLECT(Activity, account, market, kind, token, amount, base, quote, fee, order)

      struct MarketCreated
      {
         std::uint32_t market = 0;
         std::uint32_t base   = 0;
         std::uint32_t quote  = 0;
      };
      PSIO_REFLECT(MarketCreated, market, base, quote)

      struct PoolChanged
      {
         std::uint32_t market    = 0;
         std::uint64_t poolBase  = 0;
         std::uint64_t poolQuote = 0;
         std::uint64_t shares    = 0;
         std::uint64_t feeBase   = 0;
         std::uint64_t feeQuote  = 0;
      };
      PSIO_REFLECT(PoolChanged, market, poolBase, poolQuote, shares, feeBase, feeQuote)

      struct LevelChanged
      {
         std::uint32_t market     = 0;
         std::uint8_t  side       = 0;
         std::uint16_t m          = 0;
         std::int8_t   x          = 0;
         std::uint32_t generation = 0;
         std::uint64_t remaining  = 0;
         u128          shares     = 0;
         u128          acc        = 0;
         bool          open       = false;
      };
      PSIO_REFLECT(LevelChanged, market, side, m, x, generation, remaining, shares, acc, open)

      struct BalanceChanged
      {
         psibase::AccountNumber account;
         std::uint32_t          token  = 0;
         std::uint64_t          amount = 0;
      };
      PSIO_REFLECT(BalanceChanged, account, token, amount)

      struct OrderChanged
      {
         psibase::AccountNumber account;
         std::uint64_t          order      = 0;
         std::uint32_t          market     = 0;
         std::uint8_t           side       = 0;
         std::uint16_t          m          = 0;
         std::int8_t            x          = 0;
         std::uint32_t          generation = 0;
         u128                   shares     = 0;
         u128                   acc0       = 0;
         std::uint64_t          taken      = 0;
         bool                   open       = false;
      };
      PSIO_REFLECT(OrderChanged,
                   account,
                   order,
                   market,
                   side,
                   m,
                   x,
                   generation,
                   shares,
                   acc0,
                   taken,
                   open)

      struct PoolShareChanged
      {
         psibase::AccountNumber account;
         std::uint32_t          market = 0;
         std::uint64_t          shares = 0;
      };
      PSIO_REFLECT(PoolShareChanged, account, market, shares)

      /// One candle of a market's trades, which the query `candles` answers
      /// with (it is no event; the index service keeps it, TradeCandles.hpp):
      /// the trades of the `interval` seconds from `start`, seconds since
      /// 1970 and a multiple of the interval. A trade's price is quote /
      /// base of its `traded` record; open, high, low and close are each the
      /// pair of the trade that set it. The two volumes and the count hold
      /// at their maximum.
      struct Candle
      {
         std::uint32_t start       = 0;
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
      PSIO_REFLECT(Candle,
                   start,
                   openQuote,
                   openBase,
                   highQuote,
                   highBase,
                   lowQuote,
                   lowBase,
                   closeQuote,
                   closeBase,
                   volumeBase,
                   volumeQuote,
                   trades)

      class Trade : public psibase::Service
      {
        public:
         static constexpr auto service = psibase::AccountNumber("trade");
         /// The query service (GraphQL text and pql)
         static constexpr auto queryService = psibase::AccountNumber("trade+1");
         /// The index service: it keeps the trades and each account's
         /// history, on an index thread
         static constexpr auto indexService = psibase::AccountNumber("trade+2");
         /// The kind of the address an account sets funds aside at for a
         /// deposit: `{account, trade, setAside}` in the token service
         static constexpr std::uint8_t setAside = 16;

         /// Adds `amount` of what the sender has set aside for the service
         /// in the token service, at `{sender, trade, 16}`, to its balance
         /// here.
         void deposit(std::uint32_t token, std::uint64_t amount);
         /// Sends `amount` of the sender's balance here to its balance in
         /// the token service.
         void withdraw(std::uint32_t token, std::uint64_t amount);
         /// A new market with a pool of `x0` base and `y0` quote.
         std::uint32_t create(std::uint32_t base,
                              std::uint32_t quote,
                              std::uint64_t x0,
                              std::uint64_t y0);
         /// Adds to the pool for `shares` pool shares.
         void join(std::uint32_t market, std::uint64_t shares);
         /// Gives back `shares` pool shares for their part of the pool.
         void leave(std::uint32_t market, std::uint64_t shares);
         /// A resting order of `amount` of the offered asset (bid: quote,
         /// ask: base) at the price `m * 2^x`.
         std::uint64_t place(std::uint32_t market,
                             std::uint8_t  side,
                             std::uint16_t m,
                             std::int8_t   x,
                             std::uint64_t amount);
         /// Takes the order off the book: what is left of it and what it
         /// earned go to the owner's balance.
         void cancel(std::uint64_t order);
         /// Pays the owner what the order has earned so far.
         void claim(std::uint64_t order);
         /// Buys or sells `amount` base against the pool and the book, down
         /// to `limit`; with `rest`, what is left rests at the limit.
         TakeResult take(std::uint32_t        market,
                         std::uint8_t         side,
                         std::uint64_t        amount,
                         std::optional<Price> limit,
                         bool                 rest);
      };

      // clang-format off
      PSIO_REFLECT(Trade,
         method(deposit, token, amount),
         method(withdraw, token, amount),
         method(create, base, quote, x0, y0),
         method(join, market, shares),
         method(leave, market, shares),
         method(place, market, side, m, x, amount),
         method(cancel, order),
         method(claim, order),
         method(take, market, side, amount, limit, rest),
      );
      PSIBASE_REFLECT_TABLES(Trade)
      // clang-format on
   }  // namespace TradeNs
}  // namespace UserService
