// `trade+1`, the query service of `trade`: GraphQL text on `/graphql` and
// pql on `/pql` and `/pql-schema`, from one root with two halves that are
// kept apart:
//
//    public { markets, market, levels, trades, candles }   the same for everybody
//    me(user) { balances, orders, poolShares, history }   for `user` alone
//
// Nothing under `public` looks at who asks, so one answer serves every caller
// until the next block. `me(user)` is refused here unless the request's
// signed-in user is `user`.
//
// The rows are the action service's own (TradeTables.hpp), read as they lie;
// `trades`, `candles` and `history` are read from the rows the index service
// keeps in its index thread's database (TradeWire.hpp, TradeCandles.hpp).
// Every list is a page of at most 100 rows, walked in key order from a
// cursor: no query reads more rows than it returns, plus one to know whether
// there are more.

#include <psibase/Rpc.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/psibase.hpp>
#include <psibase/serveGraphQL.hpp>
#include <psio/graphql/pql.hpp>
#include <services/system/HttpServer.hpp>
#include <services/user/Trade.hpp>
#include <services/user/TradeCandles.hpp>
#include <services/user/TradeChain.hpp>
#include <services/user/TradeWire.hpp>

namespace UserService
{
   namespace TradeNs
   {
      using namespace psibase;

      // ── what the queries return ─────────────────────────────────────────

      struct Market
      {
         std::uint32_t id        = 0;
         std::uint32_t base      = 0;
         std::uint32_t quote     = 0;
         std::uint64_t poolBase  = 0;
         std::uint64_t poolQuote = 0;
         std::uint64_t shares    = 0;
         std::uint64_t feeBase   = 0;
         std::uint64_t feeQuote  = 0;
      };
      PSIO_REFLECT(Market, id, base, quote, poolBase, poolQuote, shares, feeBase, feeQuote)

      struct Level
      {
         std::uint16_t m          = 0;
         std::int8_t   x          = 0;
         std::uint32_t generation = 0;
         std::uint64_t remaining  = 0;
         u128          shares     = 0;
         u128          acc        = 0;
      };
      PSIO_REFLECT(Level, m, x, generation, remaining, shares, acc)

      struct TradeEntry
      {
         std::uint32_t market   = 0;
         std::uint8_t  side     = 0;
         std::uint64_t base     = 0;
         std::uint64_t quote    = 0;
         std::uint64_t fee      = 0;
         std::uint64_t poolBase = 0;
         std::uint32_t legs     = 0;
      };
      PSIO_REFLECT(TradeEntry, market, side, base, quote, fee, poolBase, legs)
      PSIO_TYPE_ATTRS(TradeEntry, psio::graphql::name_as{"Trade"})

      struct Balance
      {
         std::uint32_t token  = 0;
         std::uint64_t amount = 0;
      };
      PSIO_REFLECT(Balance, token, amount)

      struct Order
      {
         std::uint64_t id         = 0;
         std::uint32_t market     = 0;
         std::uint8_t  side       = 0;
         std::uint16_t m          = 0;
         std::int8_t   x          = 0;
         std::uint32_t generation = 0;
         u128          shares     = 0;
         u128          acc0       = 0;
         std::uint64_t taken      = 0;
         std::uint64_t remaining  = 0;
         std::uint64_t claimable  = 0;
         bool          open       = false;
      };
      PSIO_REFLECT(Order,
                   id,
                   market,
                   side,
                   m,
                   x,
                   generation,
                   shares,
                   acc0,
                   taken,
                   remaining,
                   claimable,
                   open)

      struct PoolShare
      {
         std::uint32_t market = 0;
         std::uint64_t shares = 0;
      };
      PSIO_REFLECT(PoolShare, market, shares)

      struct HistoryEntry
      {
         AccountNumber account;
         std::uint32_t market = 0;
         std::uint8_t  kind   = 0;
         std::uint32_t token  = 0;
         std::uint64_t amount = 0;
         std::uint64_t base   = 0;
         std::uint64_t quote  = 0;
         std::uint64_t fee    = 0;
         std::uint64_t order  = 0;
      };
      PSIO_REFLECT(HistoryEntry, account, market, kind, token, amount, base, quote, fee, order)

      // ── the rows ────────────────────────────────────────────────────────

      namespace
      {
         constexpr std::uint32_t none     = ~std::uint32_t{0};
         constexpr std::int32_t  pageSize = 100;

         // Opened when a query first needs them, closed when the request ends
         KvHandle tradeRows = KvHandle::invalid;
         KvHandle indexRows = KvHandle::invalid;

         const char* chars(const std::uint8_t* key)
         {
            return reinterpret_cast<const char*>(key);
         }

         KvHandle rows()
         {
            if (tradeRows == KvHandle::invalid)
               tradeRows = Rows::open(Trade::queryService.value, Rows::serviceDb, Rows::read,
                                      Trade::service.value);
            return tradeRows;
         }
         /// The index service's rows, in its index thread's database, as the
         /// block before left them. The `db` service gives them to the query
         /// service of the same app. (Where a chain's `db` does not have that
         /// rule yet and this service was installed privileged for a
         /// measurement, it opens the database itself.)
         KvHandle indexed()
         {
            if (indexRows == KvHandle::invalid)
            {
               auto code = Native::tables(KvMode::read).open<CodeTable>().get(Trade::queryService);
               if (code && (code->flags & CodeRow::isPrivileged))
               {
                  char                prefix[8];
                  const std::uint64_t owner = Trade::indexService.value;
                  for (int i = 0; i < 8; ++i)
                     prefix[i] = static_cast<char>(owner >> (56 - 8 * i));
                  indexRows = raw::kvOpen(static_cast<DbId>(Index::database), prefix, 8, KvMode::read);
               }
               else
                  indexRows = Rows::open(Trade::queryService.value, Index::database, Rows::read,
                                         Trade::indexService.value);
            }
            return indexRows;
         }
         void closeRows()
         {
            if (tradeRows != KvHandle::invalid)
               kvClose(tradeRows);
            if (indexRows != KvHandle::invalid)
               kvClose(indexRows);
            tradeRows = indexRows = KvHandle::invalid;
         }

         template <typename Row>
         bool get(const Key& k, Row& row)
         {
            if (raw::kvGet(rows(), chars(k.b), k.n) == none)
               return false;
            raw::getResult(reinterpret_cast<char*>(&row), Row::size, 0);
            return true;
         }

         /// One page of the rows whose key starts with `prefix`, in key
         /// order, after the cursor (the rest of a row's key). `node` makes
         /// the row a node, or refuses it.
         template <typename Node, typename F>
         auto page(KvHandle                          handle,
                   const Key&                        prefix,
                   std::uint32_t                     keyRest,
                   const std::optional<std::int32_t>& first,
                   const std::optional<std::string>&  after,
                   F&& node) -> psio::graphql::result<psio::graphql::connection<Node>>
         {
            if (first && *first < 0)
               return psio::graphql::fail("Argument \"first\" must not be negative.");
            const std::int32_t limit = first && *first < pageSize ? *first : pageSize;

            char          key[48];
            std::uint32_t n = prefix.n;
            std::memcpy(key, prefix.b, n);
            if (after)
            {
               std::vector<char> cursor;
               if (!psio::graphql::detail::cursor_bytes(*after, cursor) || cursor.size() != keyRest)
                  return psio::graphql::fail("Argument \"after\" is not a cursor.");
               std::memcpy(key + n, cursor.data(), keyRest);
               n += keyRest;
               key[n++] = 0;  // the first key after it
            }
            psio::graphql::connection_builder<Node> out;
            out.reserve(limit);
            char value[96];  // (the longest row read here: a candle, 89 bytes)
            bool more = false;
            for (;;)
            {
               const std::uint32_t size = raw::kvGreaterEqual(handle, key, n, prefix.n);
               if (size == none)
                  break;
               if (static_cast<std::int32_t>(out.size()) == limit)
               {
                  more = true;
                  break;
               }
               raw::getResult(value, sizeof(value), 0);
               n = raw::getKey(key, sizeof(key) - 1);
               if (n != prefix.n + keyRest)
                  break;  // (not a row of this table: cannot be)
               out.add(node(reinterpret_cast<const std::uint8_t*>(key), value, size),
                       std::span<const char>{key + prefix.n, keyRest});
               key[n++] = 0;
            }
            return std::move(out).finish(after.has_value(), more);
         }

         Market marketOf(std::uint32_t id, const MarketRow& mk)
         {
            return Market{id, mk.base, mk.quote, mk.x, mk.y, mk.t, mk.fx, mk.fy};
         }
      }  // namespace

      // ── public ──────────────────────────────────────────────────────────

      struct Public
      {
         auto markets(std::optional<std::int32_t> first, std::optional<std::string> after) const
         {
            return page<Market>(rows(), Key{Table::market}, 4, first, after,
                                [](const std::uint8_t* key, const char* value, std::uint32_t)
                                {
                                   MarketRow mk;
                                   std::memcpy(&mk, value, MarketRow::size);
                                   return marketOf(readU32(key + 1), mk);
                                });
         }
         std::optional<Market> market(std::uint32_t id) const
         {
            MarketRow mk;
            if (!get(marketKey(id), mk))
               return std::nullopt;
            return marketOf(id, mk);
         }
         /// The open levels of one side of a market's book, best price first
         auto levels(std::uint32_t               market,
                     std::uint8_t                side,
                     std::optional<std::int32_t> first,
                     std::optional<std::string>  after) const
         {
            return page<Level>(rows(), bookSideKey(market, side), 3, first, after,
                               [side](const std::uint8_t* key, const char* value, std::uint32_t)
                               {
                                  GenRow gen;
                                  std::memcpy(&gen, value, GenRow::size);
                                  const std::uint32_t price = bookPrice(side & 1, readU24(key + 6));
                                  return Level{static_cast<std::uint16_t>(priceM(price)),
                                               static_cast<std::int8_t>(priceX(price)),
                                               gen.g,
                                               gen.r,
                                               gen.s,
                                               gen.acc};
                               });
         }
         /// The trades of a market, newest first
         auto trades(std::uint32_t               market,
                     std::optional<std::int32_t> first,
                     std::optional<std::string>  after) const
         {
            return page<TradeEntry>(indexed(), Index::tradesPrefix(market), 8, first, after,
                                    [](const std::uint8_t*, const char* value, std::uint32_t size)
                                    {
                                       TradedRec t;
                                       Wire::readTraded(value, size, t);
                                       return TradeEntry{t.market, t.side,     t.base, t.quote,
                                                         t.fee,    t.poolBase, t.legs};
                                    });
         }
         /// The candles of one series of a market, newest first: `interval`
         /// is 60, 300, 3600 or 86400 seconds. A candle with no trade is not
         /// there.
         auto candles(std::uint32_t               market,
                      std::uint32_t               interval,
                      std::optional<std::int32_t> first,
                      std::optional<std::string>  after) const
             -> psio::graphql::result<psio::graphql::connection<Candle>>
         {
            const std::uint32_t series = Candles::seriesOf(interval);
            if (series == Candles::series)
               return psio::graphql::fail("bad interval");
            return page<Candle>(indexed(), Index::candlesPrefix(market, series), 4, first, after,
                                [](const std::uint8_t*, const char* value, std::uint32_t size)
                                {
                                   CandleRec c;
                                   Wire::readCandle(value, size, c);
                                   return Candle{c.start,      c.openQuote,  c.openBase,
                                                 c.highQuote,  c.highBase,   c.lowQuote,
                                                 c.lowBase,    c.closeQuote, c.closeBase,
                                                 c.volumeBase, c.volumeQuote, c.trades};
                                });
         }
      };
      PSIO_REFLECT(Public,
                   method(markets, first, after),
                   method(market, id),
                   method(levels, market, side, first, after),
                   method(trades, market, first, after),
                   method(candles, market, interval, first, after))

      // ── personal ────────────────────────────────────────────────────────

      struct Me
      {
         AccountNumber user;

         auto balances(std::optional<std::int32_t> first, std::optional<std::string> after) const
         {
            return page<Balance>(rows(), Key{Table::balance}.u64(user.value), 4, first, after,
                                 [](const std::uint8_t* key, const char* value, std::uint32_t)
                                 {
                                    Balance b{readU32(key + 9), 0};
                                    std::memcpy(&b.amount, value, 8);
                                    return b;
                                 });
         }
         /// The account's orders in a market, oldest first, each with what
         /// it has left and what it may claim now
         auto orders(std::uint32_t               market,
                     std::optional<std::int32_t> first,
                     std::optional<std::string>  after) const
         {
            return page<Order>(
                rows(), mineKey(user.value, market), 8, first, after,
                [](const std::uint8_t* key, const char*, std::uint32_t)
                {
                   const std::uint64_t id = readU64(key + 13);
                   OrderRow            o;
                   GenRow              gen;
                   bool                open = false;
                   if (get(orderKey(id), o))
                   {
                      open = get(bookKey(o.market, o.side(), o.price()), gen) && gen.g == o.g;
                      if (!open && !get(closedKey(o.market, o.side(), o.price(), o.g), gen))
                         gen = GenRow{};
                   }
                   const OrderWorth w = worth(o, gen);
                   return Order{id,
                                o.market,
                                o.side(),
                                static_cast<std::uint16_t>(priceM(o.price())),
                                static_cast<std::int8_t>(priceX(o.price())),
                                o.g,
                                o.s,
                                o.acc0,
                                o.taken,
                                w.remaining,
                                w.claimable,
                                open};
                });
         }
         auto poolShares(std::optional<std::int32_t> first, std::optional<std::string> after) const
         {
            return page<PoolShare>(rows(), Key{Table::share}.u64(user.value), 4, first, after,
                                   [](const std::uint8_t* key, const char* value, std::uint32_t)
                                   {
                                      PoolShare s{readU32(key + 9), 0};
                                      std::memcpy(&s.shares, value, 8);
                                      return s;
                                   });
         }
         /// What the account did in a market, newest first (deposits and
         /// withdrawals: market 0)
         auto history(std::uint32_t               market,
                      std::optional<std::int32_t> first,
                      std::optional<std::string>  after) const
         {
            return page<HistoryEntry>(indexed(), Index::historyPrefix(user.value, market), 8, first,
                                      after,
                                      [](const std::uint8_t*, const char* value, std::uint32_t size)
                                      {
                                         ActivityRec a;
                                         Wire::readActivity(value, size, a);
                                         return HistoryEntry{AccountNumber{a.account},
                                                             a.market,
                                                             a.kind,
                                                             a.token,
                                                             a.amount,
                                                             a.base,
                                                             a.quote,
                                                             a.fee,
                                                             a.order};
                                      });
         }
      };
      PSIO_REFLECT(Me,
                   attr(user, psio::graphql::hidden),
                   method(balances, first, after),
                   method(orders, market, first, after),
                   method(poolShares, first, after),
                   method(history, market, first, after))

      struct Query
      {
         // Who is signed in, as the HTTP server says; nobody for a request
         // that came any other way
         std::optional<AccountNumber> user;
         Public                       public_;

         auto me(AccountNumber user) const -> psio::graphql::result<Me>
         {
            if (!this->user || *this->user != user)
               return psio::graphql::fail("permission denied");
            return Me{user};
         }
      };
      PSIO_REFLECT(Query,
                   attr(user, psio::graphql::hidden),
                   attr(public_, psio::graphql::name_as{"public"}),
                   method(me, user))

      class RTrade : public Service
      {
        public:
         static constexpr auto service = Trade::queryService;

         auto serveSys(HttpRequest                  request,
                       std::optional<std::int32_t>  socket,
                       std::optional<AccountNumber> user) -> std::optional<HttpReply>
         {
            // The user is only what the HTTP server says it is.
            if (getSender() != SystemService::HttpServer::service)
               user.reset();
            Query root{user, {}};

            struct Close
            {
               ~Close() { closeRows(); }
            } close;

            using Pql = psio::graphql::pql::service<Query>;
            auto path = request.path();
            if (path == "/pql" && request.method == "POST")
               return HttpReply{.contentType = "application/octet-stream",
                                .body        = Pql::answer(root, request.body)};
            if (path == "/pql-schema" && request.method == "GET")
               return HttpReply{.contentType = "application/octet-stream",
                                .body        = Pql::schema_bytes()};

            if (auto result = serveGraphQL(request, root))
               return result;
            return std::nullopt;
         }
      };
      PSIO_REFLECT(RTrade, method(serveSys, request, socket, user))
      PSIBASE_REFLECT_TABLES(RTrade)
   }  // namespace TradeNs
}  // namespace UserService

PSIBASE_DISPATCH(UserService::TradeNs::RTrade)
