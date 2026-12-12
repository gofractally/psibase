// `trade` on a test chain: the three services as they are installed, the
// token service as it is at head, the events as a node would deliver them,
// the index service on its index thread, and the queries over HTTP.
//
// What is held here to the standard: every action and every text it refuses
// with, in the order the checks are written; the pinned numbers, with the
// events they send; who may do what; and, for every query, that a page which
// has the query's answer and the events since can work out the present
// answer without asking again (the replay test of the app guide).

#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/UiEvent.hpp>
#include <psibase/schema.hpp>
#include <psio/graphql/pql.hpp>
#include <psio/graphql/pql_client.hpp>
#include <psio/json.hpp>
#include <psio/json_value.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/Db.hpp>
#include <services/system/HttpServer.hpp>
#include <services/system/SetCode.hpp>
#include <services/user/Tokens.hpp>
#include <services/user/Trade.hpp>
#include <services/user/TradeChain.hpp>
#include <services/user/TradeWire.hpp>

#include "Probe.hpp"

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <format>
#include <map>
#include <set>

using namespace psibase;
using namespace UserService;
using namespace UserService::TradeNs;

namespace
{
   using u64  = std::uint64_t;
   using u32  = std::uint32_t;
   using Json = psio::json_value;

   // ── the events, as a node holds them ───────────────────────────────────

   /// An event as a node holds it: who may read it, which event, its data
   struct Seen
   {
      bool              everyone = false;
      std::vector<u64>  readers;
      unsigned          bit = 0;
      std::vector<char> data;
      std::int64_t      time = 0;  // its block's: microseconds since 1970
   };

   template <typename T>
   T load(const std::vector<char>& bytes, std::size_t at)
   {
      T v;
      REQUIRE(at + sizeof(T) <= bytes.size());
      std::memcpy(&v, bytes.data() + at, sizeof(T));
      return v;
   }

   Seen decode(const EmittedEvent& e)
   {
      Seen              out;
      const auto&       b        = e.event;
      const std::size_t audience = 2 + load<std::uint16_t>(b, 2);
      const std::size_t body     = 2 + load<std::uint16_t>(b, 4);
      if (load<std::uint8_t>(b, audience) == 1)
         out.everyone = true;
      else
         for (std::size_t at = audience + 5; at + 8 <= body; at += 8)
            out.readers.push_back(load<u64>(b, at));
      REQUIRE(load<u64>(b, body + 2) == Trade::service.value);
      const u64 type = load<u64>(b, body + 10);
      REQUIRE((type & eventKindBits) == eventKindBit(EventKind::ui));
      while (!((type >> out.bit) & 1))
         ++out.bit;
      REQUIRE((type & eventTypeBits) == u64{1} << out.bit);
      out.data.assign(b.begin() + body + 2 + load<std::uint16_t>(b, body + 18), b.end());
      return out;
   }

   std::string dec(u128 v)
   {
      std::string out;
      do
      {
         out.insert(out.begin(), static_cast<char>('0' + static_cast<int>(v % 10)));
         v /= 10;
      } while (v != 0);
      return out;
   }

   // One line for each event: who it is for, its name, its fields. The tests
   // say what they expect with the records of Trade.hpp.
   std::string line(const Traded& r)
   {
      return std::format("everyone traded market={} side={} base={} quote={} fee={} poolBase={} legs={}",
                         r.market, +r.side, r.base, r.quote, r.fee, r.poolBase, r.legs);
   }
   std::string line(const Activity& r)
   {
      return std::format("{} activity market={} kind={} token={} amount={} base={} quote={} fee={} order={}",
                         r.account.str(), r.market, +r.kind, r.token, r.amount, r.base, r.quote,
                         r.fee, r.order);
   }
   std::string line(const MarketCreated& r)
   {
      return std::format("everyone marketCreated market={} base={} quote={}", r.market, r.base,
                         r.quote);
   }
   std::string line(const PoolChanged& r)
   {
      return std::format(
          "everyone poolChanged market={} poolBase={} poolQuote={} shares={} feeBase={} feeQuote={}",
          r.market, r.poolBase, r.poolQuote, r.shares, r.feeBase, r.feeQuote);
   }
   std::string line(const LevelChanged& r)
   {
      return std::format(
          "everyone levelChanged market={} side={} m={} x={} generation={} remaining={} shares={} acc={} open={}",
          r.market, +r.side, r.m, +r.x, r.generation, r.remaining, dec(r.shares), dec(r.acc),
          r.open);
   }
   std::string line(const BalanceChanged& r)
   {
      return std::format("{} balanceChanged token={} amount={}", r.account.str(), r.token, r.amount);
   }
   std::string line(const OrderChanged& r)
   {
      return std::format(
          "{} orderChanged order={} market={} side={} m={} x={} generation={} shares={} acc0={} taken={} open={}",
          r.account.str(), r.order, r.market, +r.side, r.m, +r.x, r.generation, dec(r.shares),
          dec(r.acc0), r.taken, r.open);
   }
   std::string line(const PoolShareChanged& r)
   {
      return std::format("{} poolShareChanged market={} shares={}", r.account.str(), r.market,
                         r.shares);
   }

   /// The record an event's data is the packing of, and nothing but it
   template <typename T>
   T unpack(const Seen& e)
   {
      T v = psio::from_pssz<T>(std::span<const char>(e.data));
      REQUIRE(psio::to_pssz(v) == e.data);
      return v;
   }

   std::string describe(const Seen& e)
   {
      std::string text;
      switch (e.bit)
      {
         case EventBit::traded:
            text = line(unpack<Traded>(e));
            break;
         case EventBit::activity:
            text = line(unpack<Activity>(e));
            break;
         case EventBit::marketCreated:
            text = line(unpack<MarketCreated>(e));
            break;
         case EventBit::poolChanged:
            text = line(unpack<PoolChanged>(e));
            break;
         case EventBit::levelChanged:
            text = line(unpack<LevelChanged>(e));
            break;
         case EventBit::balanceChanged:
            text = line(unpack<BalanceChanged>(e));
            break;
         case EventBit::orderChanged:
            text = line(unpack<OrderChanged>(e));
            break;
         case EventBit::poolShareChanged:
            text = line(unpack<PoolShareChanged>(e));
            break;
         default:
            FAIL("an event the standard does not have: " << e.bit);
      }
      // It went to those the record is for: everybody, or the one account
      if (e.everyone)
         REQUIRE(text.starts_with("everyone "));
      else
      {
         REQUIRE(e.readers.size() == 1);
         REQUIRE(text.starts_with(AccountNumber{e.readers[0]}.str() + " "));
      }
      return text;
   }

   bool present(const char* file)
   {
      if (std::FILE* f = std::fopen(file, "rb"))
      {
         std::fclose(f);
         return true;
      }
      return false;
   }

   // ── the chain ──────────────────────────────────────────────────────────

   /// `db` with the rule that lets a query service read the rows its app's
   /// index service keeps (branch db-open-events): where a chain has it the
   /// query service needs no privilege
   constexpr const char* dbWithTheRule = "Db-open-events.wasm";

   struct Fixture
   {
      DefaultTestChain t;
      AccountNumber    alice{"alice"}, bob{"bob"}, carol{"carol"};
      u32              base = 0, quote = 0;

      /// `designed`: the index rows are read by the rule in `db`. Otherwise
      /// the query service is installed privileged and opens the index
      /// thread's database itself: an arrangement for a chain whose `db`
      /// does not have the rule yet, and nothing to ship.
      explicit Fixture(bool designed = false, const char* actions = "Trade.wasm")
      {
         using namespace SystemService;
         if (designed)
            REQUIRE(show(false, t.pushTransaction(t.makeTransaction(
                                    {transactor<SetCode>{Db::service, SetCode::service}.setCode(
                                        Db::service, 0, 0, readWholeFile(dbWithTheRule))}))) == "");
         install(Trade::service, actions, 0);
         install(Trade::queryService, "RTrade.wasm", designed ? 0 : CodeRow::isPrivileged);
         install(Trade::indexService, "TradeIndex.wasm", 0);
         REQUIRE(t.from(Trade::service)
                     .to<HttpServer>()
                     .registerServer(Trade::queryService)
                     .succeeded());
         for (auto a : {alice, bob, carol})
            t.addAccount(a);
         base  = token();
         quote = token();
         t.startBlock();
         (void)t.takeEvents();
      }

      /// An account and its code. A sub-account (`trade+1`, `trade+2`) is
      /// created by its primary account.
      void install(AccountNumber account, const char* file, u64 flags = 0)
      {
         using namespace SystemService;
         const bool own     = account == Trade::queryService || account == Trade::indexService;
         const auto creator = own ? Trade::service : Accounts::service;
         REQUIRE(show(false, t.pushTransaction(t.makeTransaction(
                                 {transactor<Accounts>{creator, Accounts::service}.newAccount(
                                     account, AuthAny::service, NewAccountMode::requireNew)}))) == "");
         std::vector<Action> actions{
             transactor<SetCode>{account, SetCode::service}.setCode(account, 0, 0, readWholeFile(file))};
         if (flags)
            actions.push_back(
                transactor<SetCode>{SetCode::service, SetCode::service}.setFlags(account, flags));
         REQUIRE(show(false, t.pushTransaction(t.makeTransaction(std::move(actions)))) == "");
      }

      /// A plain token (T9): every account of the tests accepts it
      u32 token()
      {
         auto id = t.from(alice)
                       .to<Tokens>()
                       .create(Precision{4}, Quantity{u64{1} << 62})
                       .returnVal();
         REQUIRE(t.from(alice).to<Tokens>().mint(id, Quantity{u64{3} << 59}, Memo{""}).succeeded());
         for (auto a : {alice, bob, carol})
         {
            (void)t.from(a).to<Tokens>().accept(id);
            REQUIRE(t.from(a).to<Tokens>().setState(id, Tokens::State::accept).succeeded());
         }
         for (auto a : {bob, carol})
            REQUIRE(t.from(alice)
                        .to<Tokens>()
                        .transfer(id, TokensAddress::own(alice), TokensAddress::own(a),
                                  Quantity{u64{1} << 59}, Memo{""}, std::vector<std::uint8_t>{},
                                  std::uint8_t{0}, std::uint8_t{0})
                        .succeeded());
         return id;
      }
      auto as(AccountNumber a) { return t.from(a).to<Trade>(); }
      TokensAddress asideOf(AccountNumber a)
      {
         return TokensAddress::held(a, Trade::service, Trade::setAside);
      }
      /// T2: the depositor sets the amount aside for the service
      void setAside(AccountNumber a, u32 token, u64 amount)
      {
         REQUIRE(t.from(a)
                     .to<Tokens>()
                     .transfer(token, TokensAddress::own(a), asideOf(a), Quantity{amount}, Memo{""},
                               std::vector<std::uint8_t>{}, std::uint8_t{0}, std::uint8_t{0})
                     .succeeded());
      }
      void fund(AccountNumber a, u32 token, u64 amount)
      {
         setAside(a, token, amount);
         REQUIRE(as(a).deposit(token, amount).succeeded());
      }
      /// What an account has in the token service, what it has set aside
      /// for `trade`, and what `trade` holds there (T8)
      u64 outside(AccountNumber a, u32 token)
      {
         return t.from(a).to<Tokens>().getBalance(token, a).returnVal().value;
      }
      u64 aside(AccountNumber a, u32 token)
      {
         return t.from(a).to<Tokens>().getEscrow(token, asideOf(a)).returnVal().amount.value;
      }
      u64 holding(u32 token) { return outside(Trade::service, token); }

      /// The time of the chain's head and of any block of it (read from
      /// the block log: blockStore.hpp), in microseconds since 1970
      std::int64_t headTime()
      {
         return t.kvGet<StatusRow>(StatusRow::db, statusKey())
             .value()
             .head.value()
             .header.time.time_since_epoch()
             .count();
      }
      std::int64_t timeOf(u32 blockNum)
      {
         const auto row = t.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, blockNum));
         REQUIRE(!!row);
         REQUIRE(row->size() > 5);
         REQUIRE((*row)[0] == 1);
         const u32 size = load<u32>(*row, 1);
         REQUIRE(5 + std::size_t{size} <= row->size());
         const auto header =
             psio::from_pssz<BlockHeader>(std::span<const char>(row->data() + 5, size));
         REQUIRE(header.blockNum == blockNum);
         return header.time.time_since_epoch().count();
      }
      /// A block of this time is begun: what is pushed next is in it
      void blockAt(std::int64_t time) { t.startBlock(BlockTime{MicroSeconds{time}}); }
      /// ... of a time this many seconds after the head's
      void later(std::int64_t seconds)
      {
         REQUIRE(seconds >= 2);
         t.startBlock();
         blockAt(headTime() + seconds * 1'000'000);
      }

      std::string query(std::string_view text)
      {
         auto reply = t.post(Trade::service, "/graphql", GraphQLBody{text});
         return std::string(reply.body.begin(), reply.body.end());
      }
      std::map<AccountNumber, std::string> logins;
      std::string queryAs(AccountNumber a, std::string_view text)
      {
         // (a login is good for many requests, and is made once)
         if (!logins.count(a))
            logins[a] = t.login(a, Trade::service);
         auto reply = t.post(Trade::service, "/graphql", GraphQLBody{text}, logins[a]);
         return std::string(reply.body.begin(), reply.body.end());
      }
      /// The events of the blocks finished since the last call
      std::vector<Seen> events()
      {
         t.startBlock();
         std::vector<Seen> out;
         for (const auto& e : t.takeEvents())
            if (e.service == Trade::service)
            {
               out.push_back(decode(e));
               out.back().time = timeOf(e.blockNum);
            }
         return out;
      }
      /// ... as text, in an order that does not matter (A10)
      std::vector<std::string> told()
      {
         std::vector<std::string> out;
         for (const auto& e : events())
            out.push_back(describe(e));
         std::sort(out.begin(), out.end());
         return out;
      }
   };

   std::vector<std::string> these(std::vector<std::string> lines)
   {
      std::sort(lines.begin(), lines.end());
      return lines;
   }

   /// The action was refused by `trade` with exactly this text
   template <typename R>
   bool refused(R&& result, std::string_view text)
   {
      const auto& error = result.trace().error;
      const auto  want  = "service 'trade' aborted with message: " + std::string(text);
      if (error && *error == want)
         return true;
      UNSCOPED_INFO("expected \"" << want << "\", got "
                                  << (error ? "\"" + *error + "\"" : std::string("success")));
      return false;
   }

   bool contains(std::string_view text, std::string_view part)
   {
      return text.find(part) != std::string_view::npos;
   }

   // ── the queries, read ──────────────────────────────────────────────────

   const Json& member(const Json& v, std::string_view key)
   {
      const Json* p = v.find(key);
      if (!p)
         FAIL("the answer has no member " << key);
      return *p;
   }
   /// An integer of an answer: a number or a string of decimal digits is the
   /// same to every reader (G2)
   u128 natural(const Json& v)
   {
      std::string_view text;
      if (const auto* n = v.as_number())
         text = n->text;
      else if (const auto* s = v.as_string())
         text = *s;
      REQUIRE(!text.empty());
      u128 out = 0;
      for (char c : text)
      {
         REQUIRE((c >= '0' && c <= '9'));
         out = out * 10 + static_cast<unsigned>(c - '0');
      }
      return out;
   }
   u64 n64(const Json& node, std::string_view key)
   {
      const u128 v = natural(member(node, key));
      REQUIRE(v <= ~u64{0});
      return static_cast<u64>(v);
   }
   u32 n32(const Json& node, std::string_view key)
   {
      const u128 v = natural(member(node, key));
      REQUIRE(v <= ~u32{0});
      return static_cast<u32>(v);
   }
   int whole(const Json& node, std::string_view key)
   {
      const auto* n = member(node, key).as_number();
      REQUIRE(n);
      const auto v = n->as_int64();
      REQUIRE(v);
      return static_cast<int>(*v);
   }
   bool flag(const Json& node, std::string_view key)
   {
      const bool* b = member(node, key).as_bool();
      REQUIRE(b);
      return *b;
   }

   struct QMarket
   {
      u32 id = 0, base = 0, quote = 0;
      u64 poolBase = 0, poolQuote = 0, shares = 0, feeBase = 0, feeQuote = 0;
      static constexpr const char* fields =
          "id base quote poolBase poolQuote shares feeBase feeQuote";
      static QMarket read(const Json& n)
      {
         return {n32(n, "id"),        n32(n, "base"),   n32(n, "quote"),   n64(n, "poolBase"),
                 n64(n, "poolQuote"), n64(n, "shares"), n64(n, "feeBase"), n64(n, "feeQuote")};
      }
      std::string text() const
      {
         return std::format("market {} base {} quote {} pool {} / {} shares {} fees {} / {}", id,
                            base, quote, poolBase, poolQuote, shares, feeBase, feeQuote);
      }
   };
   struct QLevel
   {
      u32  m = 0;
      int  x = 0;
      u32  generation = 0;
      u64  remaining  = 0;
      u128 shares = 0, acc = 0;
      static constexpr const char* fields = "m x generation remaining shares acc";
      static QLevel read(const Json& n)
      {
         return {n32(n, "m"),         whole(n, "x"),
                 n32(n, "generation"), n64(n, "remaining"),
                 natural(member(n, "shares")), natural(member(n, "acc"))};
      }
      std::string text() const
      {
         return std::format("level {} * 2^{} generation {} remaining {} shares {} acc {}", m, x,
                            generation, remaining, dec(shares), dec(acc));
      }
   };
   struct QTrade
   {
      u32 market = 0, side = 0;
      u64 base = 0, quote = 0, fee = 0, poolBase = 0;
      u32 legs = 0;
      static constexpr const char* fields = "market side base quote fee poolBase legs";
      static QTrade read(const Json& n)
      {
         return {n32(n, "market"), n32(n, "side"),     n64(n, "base"), n64(n, "quote"),
                 n64(n, "fee"),    n64(n, "poolBase"), n32(n, "legs")};
      }
      std::string text() const
      {
         return std::format("trade market {} side {} base {} quote {} fee {} poolBase {} legs {}",
                            market, side, base, quote, fee, poolBase, legs);
      }
   };
   struct QBalance
   {
      u32 token  = 0;
      u64 amount = 0;
      static constexpr const char* fields = "token amount";
      static QBalance read(const Json& n) { return {n32(n, "token"), n64(n, "amount")}; }
      std::string text() const { return std::format("token {} amount {}", token, amount); }
   };
   struct QOrder
   {
      u64  id = 0;
      u32  market = 0, side = 0, m = 0;
      int  x = 0;
      u32  generation = 0;
      u128 shares = 0, acc0 = 0;
      u64  taken = 0, remaining = 0, claimable = 0;
      bool open = false;
      static constexpr const char* fields =
          "id market side m x generation shares acc0 taken remaining claimable open";
      static QOrder read(const Json& n)
      {
         return {n64(n, "id"),
                 n32(n, "market"),
                 n32(n, "side"),
                 n32(n, "m"),
                 whole(n, "x"),
                 n32(n, "generation"),
                 natural(member(n, "shares")),
                 natural(member(n, "acc0")),
                 n64(n, "taken"),
                 n64(n, "remaining"),
                 n64(n, "claimable"),
                 flag(n, "open")};
      }
      std::string text() const
      {
         return std::format(
             "order {} market {} side {} at {} * 2^{} generation {} shares {} acc0 {} taken {} remaining {} claimable {} open {}",
             id, market, side, m, x, generation, dec(shares), dec(acc0), taken, remaining,
             claimable, open);
      }
   };
   struct QShare
   {
      u32 market = 0;
      u64 shares = 0;
      static constexpr const char* fields = "market shares";
      static QShare read(const Json& n) { return {n32(n, "market"), n64(n, "shares")}; }
      std::string text() const { return std::format("market {} shares {}", market, shares); }
   };
   struct QHistory
   {
      std::string account;
      u32         market = 0, kind = 0, token = 0;
      u64         amount = 0, base = 0, quote = 0, fee = 0, order = 0;
      static constexpr const char* fields = "account market kind token amount base quote fee order";
      static QHistory read(const Json& n)
      {
         const auto* account = member(n, "account").as_string();
         REQUIRE(account);
         return {*account,      n32(n, "market"), n32(n, "kind"), n32(n, "token"), n64(n, "amount"),
                 n64(n, "base"), n64(n, "quote"),  n64(n, "fee"),  n64(n, "order")};
      }
      std::string text() const
      {
         return std::format("{} market {} kind {} token {} amount {} base {} quote {} fee {} order {}",
                            account, market, kind, token, amount, base, quote, fee, order);
      }
   };

   struct QCandle
   {
      u32 start     = 0;
      u64 openQuote = 0, openBase = 0, highQuote = 0, highBase = 0, lowQuote = 0, lowBase = 0;
      u64 closeQuote = 0, closeBase = 0, volumeBase = 0, volumeQuote = 0;
      u32 trades = 0;
      static constexpr const char* fields =
          "start openQuote openBase highQuote highBase lowQuote lowBase closeQuote closeBase "
          "volumeBase volumeQuote trades";
      static QCandle read(const Json& n)
      {
         return {n32(n, "start"),      n64(n, "openQuote"), n64(n, "openBase"),   n64(n, "highQuote"),
                 n64(n, "highBase"),   n64(n, "lowQuote"),  n64(n, "lowBase"),    n64(n, "closeQuote"),
                 n64(n, "closeBase"),  n64(n, "volumeBase"), n64(n, "volumeQuote"), n32(n, "trades")};
      }
      std::string text() const
      {
         return std::format(
             "candle {} open {} / {} high {} / {} low {} / {} close {} / {} volume {} / {} trades {}",
             start, openQuote, openBase, highQuote, highBase, lowQuote, lowBase, closeQuote,
             closeBase, volumeBase, volumeQuote, trades);
      }
   };

   // Candles (amendment 11), as the tests have the rule: written from the
   // text of the amendment, not taken from the service's header.
   constexpr u32 intervals[] = {60, 300, 3'600, 86'400};

   /// A trade of a block of this time enters the candles of one series of
   /// its market, which lie the newest first
   void enter(std::vector<QCandle>& rows, u32 interval, std::int64_t time, u64 base, u64 quote)
   {
      REQUIRE(time >= 0);
      const u64 seconds = static_cast<u64>(time) / 1'000'000;
      const u32 start   = static_cast<u32>(seconds - seconds % interval);
      if (rows.empty() || rows.front().start != start)
      {
         REQUIRE((rows.empty() || rows.front().start < start));
         rows.insert(rows.begin(),
                     QCandle{start, quote, base, quote, base, quote, base, quote, base, base, quote, 1});
         return;
      }
      QCandle& c = rows.front();
      // a / b is above c / d where a * d is above c * b
      if (u128{quote} * c.highBase > u128{c.highQuote} * base)
      {
         c.highQuote = quote;
         c.highBase  = base;
      }
      if (u128{quote} * c.lowBase < u128{c.lowQuote} * base)
      {
         c.lowQuote = quote;
         c.lowBase  = base;
      }
      c.closeQuote = quote;
      c.closeBase  = base;
      const u128 sumBase = u128{c.volumeBase} + base, sumQuote = u128{c.volumeQuote} + quote;
      c.volumeBase  = sumBase > ~u64{0} ? ~u64{0} : static_cast<u64>(sumBase);
      c.volumeQuote = sumQuote > ~u64{0} ? ~u64{0} : static_cast<u64>(sumQuote);
      if (c.trades != ~u32{0})
         ++c.trades;
   }

   Json answer(const std::string& body)
   {
      INFO(body);
      Json doc = psio::from_ijson<Json>(body);
      REQUIRE(doc.find("errors") == nullptr);
      return doc;
   }

   /// A list of a query, whole: every page of it, walked by its cursors
   template <typename Row>
   std::vector<Row> list(Fixture&                     f,
                         std::optional<AccountNumber> user,
                         std::string_view             field,
                         std::string_view             args,
                         int                          pageSize = 100)
   {
      std::vector<Row> out;
      std::string      after;
      for (;;)
      {
         std::string a{args};
         if (!a.empty())
            a += ", ";
         a += std::format("first: {}", pageSize);
         if (!after.empty())
            a += std::format(", after: \"{}\"", after);
         const std::string inner = std::format(
             "{}({}) {{ edges {{ node {{ {} }} cursor }} pageInfo {{ hasNextPage hasPreviousPage }} }}",
             field, a, Row::fields);
         const std::string text = user ? std::format("{{ me(user: \"{}\") {{ {} }} }}", user->str(),
                                                     inner)
                                       : std::format("{{ public {{ {} }} }}", inner);
         INFO(text);
         const Json  doc   = answer(user ? f.queryAs(*user, text) : f.query(text));
         const Json& conn  = member(member(member(doc, "data"), user ? "me" : "public"), field);
         const auto* edges = member(conn, "edges").as_array();
         REQUIRE(edges);
         REQUIRE(edges->size() <= static_cast<std::size_t>(pageSize));
         for (const Json& e : *edges)
            out.push_back(Row::read(member(e, "node")));
         const Json& info = member(conn, "pageInfo");
         REQUIRE(flag(info, "hasPreviousPage") == !after.empty());
         if (!flag(info, "hasNextPage"))
            return out;
         REQUIRE(!edges->empty());
         const auto* cursor = member(edges->back(), "cursor").as_string();
         REQUIRE(cursor);
         after = *cursor;
      }
   }

   /// Every query's answer, for every market and every account of the tests
   struct Person
   {
      std::vector<QBalance>                balances;
      std::vector<QShare>                  shares;
      std::map<u32, std::vector<QOrder>>   orders;   // by market
      std::map<u32, std::vector<QHistory>> history;  // by market; 0: deposits and withdrawals
   };
   struct World
   {
      std::vector<QMarket>                               markets;
      std::map<u32, QMarket>                             market;  // `market(id)`
      std::map<std::pair<u32, u32>, std::vector<QLevel>> levels;  // by market and side
      std::map<u32, std::vector<QTrade>>                 trades;
      std::map<std::pair<u32, u32>, std::vector<QCandle>> candles;  // by market and interval
      std::map<u64, Person>                              people;
   };

   World look(Fixture& f, int pageSize = 100)
   {
      World w;
      w.markets = list<QMarket>(f, {}, "markets", "", pageSize);
      for (const auto& mk : w.markets)
      {
         const Json doc = answer(f.query(
             std::format("{{ public {{ market(id: {}) {{ {} }} }} }}", mk.id, QMarket::fields)));
         w.market[mk.id] = QMarket::read(member(member(member(doc, "data"), "public"), "market"));
         for (u32 side : {u32{bid}, u32{ask}})
            w.levels[{mk.id, side}] = list<QLevel>(
                f, {}, "levels", std::format("market: {}, side: {}", mk.id, side), pageSize);
         w.trades[mk.id] =
             list<QTrade>(f, {}, "trades", std::format("market: {}", mk.id), pageSize);
         for (u32 interval : intervals)
            w.candles[{mk.id, interval}] = list<QCandle>(
                f, {}, "candles", std::format("market: {}, interval: {}", mk.id, interval), pageSize);
      }
      for (auto a : {f.alice, f.bob, f.carol})
      {
         Person& p  = w.people[a.value];
         p.balances = list<QBalance>(f, a, "balances", "", pageSize);
         // (the standard does not say in what order balances come)
         std::sort(p.balances.begin(), p.balances.end(),
                   [](const QBalance& l, const QBalance& r) { return l.token < r.token; });
         p.shares     = list<QShare>(f, a, "poolShares", "", pageSize);
         p.history[0] = list<QHistory>(f, a, "history", "market: 0", pageSize);
         for (const auto& mk : w.markets)
         {
            const std::string arg = std::format("market: {}", mk.id);
            p.orders[mk.id]       = list<QOrder>(f, a, "orders", arg, pageSize);
            p.history[mk.id]      = list<QHistory>(f, a, "history", arg, pageSize);
         }
      }
      return w;
   }

   /// The answers as text, each list under the query it is the answer of
   using Sections = std::map<std::string, std::vector<std::string>>;

   template <typename Row>
   void section(Sections& s, std::string label, const std::vector<Row>& rows)
   {
      if (rows.empty())
         return;
      auto& out = s[std::move(label)];
      for (const auto& r : rows)
         out.push_back(r.text());
   }
   Sections sections(const World& w)
   {
      Sections s;
      section(s, "markets", w.markets);
      for (const auto& [id, mk] : w.market)
         s[std::format("market({})", id)].push_back(mk.text());
      for (const auto& [key, rows] : w.levels)
         section(s, std::format("levels(market {}, side {})", key.first, key.second), rows);
      for (const auto& [id, rows] : w.trades)
         section(s, std::format("trades(market {})", id), rows);
      for (const auto& [key, rows] : w.candles)
         section(s, std::format("candles(market {}, interval {})", key.first, key.second), rows);
      for (const auto& [who, p] : w.people)
      {
         const std::string name = AccountNumber{who}.str();
         section(s, name + " balances", p.balances);
         section(s, name + " poolShares", p.shares);
         for (const auto& [id, rows] : p.orders)
            section(s, std::format("{} orders(market {})", name, id), rows);
         for (const auto& [id, rows] : p.history)
            section(s, std::format("{} history(market {})", name, id), rows);
      }
      return s;
   }

   /// T6: what the books say `trade` holds of a token: the balances, the
   /// pools and their fee pots, and what every order has left and may claim
   u64 booked(const World& w, u32 token)
   {
      u128 sum = 0;
      for (const auto& mk : w.markets)
      {
         if (mk.base == token)
            sum += u128{mk.poolBase} + mk.feeBase;
         if (mk.quote == token)
            sum += u128{mk.poolQuote} + mk.feeQuote;
      }
      for (const auto& [who, p] : w.people)
      {
         for (const auto& b : p.balances)
            if (b.token == token)
               sum += b.amount;
         for (const auto& [id, rows] : p.orders)
            for (const auto& o : rows)
            {
               const QMarket& mk = w.market.at(id);
               if ((o.side == bid ? mk.quote : mk.base) == token)
                  sum += o.remaining;
               if ((o.side == bid ? mk.base : mk.quote) == token)
                  sum += o.claimable;
            }
      }
      REQUIRE(sum <= ~u64{0});
      return static_cast<u64>(sum);
   }

   // ── a page ─────────────────────────────────────────────────────────────

   /// What a page holds: the answers it once asked for, brought up to date
   /// by the events alone. `apply` reads nothing but the event and what the
   /// page already has.
   struct Mirror
   {
      World w;
      /// What the events have said of a level's generations
      struct Gen
      {
         u64  remaining = 0;
         u128 shares = 0, acc = 0;
         bool open = false;
      };
      std::map<std::tuple<u32, u32, u32, int, u32>, Gen> gens;

      /// An order's two computed figures, from its own and its
      /// generation's (section 2 of the standard)
      static void revalue(QOrder& o, const Gen& g)
      {
         REQUIRE((g.remaining == 0 || o.shares <= ~u128{0} / g.remaining));
         o.remaining       = g.shares ? static_cast<u64>(o.shares * g.remaining / g.shares) : 0;
         const u128 gained = g.acc - o.acc0;
         REQUIRE((o.shares == 0 || gained <= ~u128{0} / o.shares));
         o.claimable = static_cast<u64>((o.shares * gained) >> 64) - o.taken;
         o.open      = g.open;
      }
      QMarket& marketOf(u32 id)
      {
         for (auto& mk : w.markets)
            if (mk.id == id)
               return mk;
         w.markets.push_back(QMarket{.id = id});
         return w.markets.back();
      }

      void apply(const Seen& e)
      {
         switch (e.bit)
         {
            case EventBit::traded:
            {
               const auto r    = unpack<Traded>(e);
               auto&      rows = w.trades[r.market];
               rows.insert(rows.begin(),
                           QTrade{r.market, r.side, r.base, r.quote, r.fee, r.poolBase, r.legs});
               // ... and it enters the newest candle of each interval, or
               // begins one (C3)
               for (u32 interval : intervals)
                  enter(w.candles[{r.market, interval}], interval, e.time, r.base, r.quote);
               break;
            }
            case EventBit::activity:
            {
               const auto r    = unpack<Activity>(e);
               auto&      rows = w.people[e.readers.at(0)].history[r.market];
               rows.insert(rows.begin(), QHistory{r.account.str(), r.market, r.kind, r.token,
                                                  r.amount, r.base, r.quote, r.fee, r.order});
               break;
            }
            case EventBit::marketCreated:
            {
               const auto r       = unpack<MarketCreated>(e);
               QMarket&   mk      = marketOf(r.market);
               mk.base            = r.base;
               mk.quote           = r.quote;
               w.market[r.market] = mk;
               break;
            }
            case EventBit::poolChanged:
            {
               const auto r       = unpack<PoolChanged>(e);
               QMarket&   mk      = marketOf(r.market);
               mk.poolBase        = r.poolBase;
               mk.poolQuote       = r.poolQuote;
               mk.shares          = r.shares;
               mk.feeBase         = r.feeBase;
               mk.feeQuote        = r.feeQuote;
               w.market[r.market] = mk;
               break;
            }
            case EventBit::levelChanged:
            {
               const auto r    = unpack<LevelChanged>(e);
               auto&      rows = w.levels[{r.market, r.side}];
               std::erase_if(rows, [&](const QLevel& l) { return l.m == r.m && l.x == r.x; });
               if (r.open && r.remaining != 0)
               {
                  // The best price first: the lowest ask, the highest bid
                  const auto after = [&](const QLevel& l)
                  {
                     const auto mine = std::pair{int{r.x}, u32{r.m}}, its = std::pair{l.x, l.m};
                     return r.side == ask ? mine < its : mine > its;
                  };
                  rows.insert(std::find_if(rows.begin(), rows.end(), after),
                              QLevel{r.m, r.x, r.generation, r.remaining, r.shares, r.acc});
               }
               const Gen g{r.remaining, r.shares, r.acc, r.open};
               gens[{r.market, r.side, r.m, r.x, r.generation}] = g;
               // What every order of the generation has left and may claim
               for (auto& [who, p] : w.people)
                  for (auto& o : p.orders[r.market])
                     if (o.side == r.side && o.m == r.m && o.x == r.x &&
                         o.generation == r.generation)
                        revalue(o, g);
               break;
            }
            case EventBit::balanceChanged:
            {
               const auto r    = unpack<BalanceChanged>(e);
               auto&      rows = w.people[e.readers.at(0)].balances;
               std::erase_if(rows, [&](const QBalance& b) { return b.token == r.token; });
               if (r.amount != 0)
                  rows.insert(std::find_if(rows.begin(), rows.end(),
                                           [&](const QBalance& b) { return b.token > r.token; }),
                              QBalance{r.token, r.amount});
               break;
            }
            case EventBit::orderChanged:
            {
               const auto r    = unpack<OrderChanged>(e);
               auto&      rows = w.people[e.readers.at(0)].orders[r.market];
               const auto at   = std::find_if(rows.begin(), rows.end(),
                                              [&](const QOrder& o) { return o.id == r.order; });
               if (!r.open)
               {
                  if (at != rows.end())
                     rows.erase(at);
                  break;
               }
               if (at != rows.end())
               {
                  // It was paid: what it has earned is what it was
                  const u64 earned = at->claimable + at->taken;
                  at->taken        = r.taken;
                  at->claimable    = earned - r.taken;
                  break;
               }
               // A new order is of its level's open generation
               QOrder o{r.order,  r.market, r.side,  r.m, r.x, r.generation,
                        r.shares, r.acc0,   r.taken, 0,   0,   true};
               if (const auto g = gens.find({r.market, r.side, r.m, r.x, r.generation});
                   g != gens.end())
                  revalue(o, g->second);
               rows.insert(std::find_if(rows.begin(), rows.end(),
                                        [&](const QOrder& other) { return other.id > o.id; }),
                           o);
               break;
            }
            case EventBit::poolShareChanged:
            {
               const auto r    = unpack<PoolShareChanged>(e);
               auto&      rows = w.people[e.readers.at(0)].shares;
               std::erase_if(rows, [&](const QShare& s) { return s.market == r.market; });
               if (r.shares != 0)
                  rows.insert(std::find_if(rows.begin(), rows.end(),
                                           [&](const QShare& s) { return s.market > r.market; }),
                              QShare{r.market, r.shares});
               break;
            }
            default:
               FAIL("an event the standard does not have: " << e.bit);
         }
      }
   };

   /// The page against the chain: every query asked again
   void compare(Fixture& f, const Mirror& page, std::string_view after)
   {
      // (`trades` and `history` are read a block behind)
      f.t.startBlock();
      f.t.startBlock();
      const World now  = look(f);
      const auto  mine = sections(page.w), fresh = sections(now);
      INFO("after: " << after);
      std::set<std::string> labels;
      for (const auto& [label, rows] : mine)
         labels.insert(label);
      for (const auto& [label, rows] : fresh)
         labels.insert(label);
      static const std::vector<std::string> nothing;
      for (const auto& label : labels)
      {
         INFO(label);
         const auto a = mine.find(label), b = fresh.find(label);
         CHECK((a == mine.end() ? nothing : a->second) == (b == fresh.end() ? nothing : b->second));
      }
      // T6: the token service holds for `trade` at least what its books say
      for (u32 token : {f.base, f.quote})
      {
         INFO("token " << token);
         CHECK(f.holding(token) >= booked(now, token));
      }
   }

   /// A walk through every action in every way that changes a query, the
   /// page compared with the chain after each
   void replay(Fixture& f)
   {
      const auto alice = f.alice, bob = f.bob, carol = f.carol;
      for (auto a : {alice, bob, carol})
      {
         f.fund(a, f.base, 10'000'000'000'000);
         f.fund(a, f.quote, 10'000'000'000'000);
      }
      // What the page starts from: a market, a level partly taken, trades
      REQUIRE(f.as(alice).create(f.base, f.quote, 1'000'000'000, 100'000'000'000).returnVal() == 1);
      const u64 first = f.as(carol).place(1, ask, 801, -3, 300'000).returnVal();
      REQUIRE(f.as(bob).take(1, buy, 100'000, std::nullopt, false).succeeded());
      REQUIRE(f.as(bob).take(1, buy, 700'000, std::nullopt, false).succeeded());
      (void)f.events();
      f.t.startBlock();
      f.t.startBlock();

      Mirror page;
      page.w = look(f);
      {
         const auto s = sections(page.w);
         REQUIRE(s.count("markets"));
         REQUIRE(s.count("levels(market 1, side 1)"));
         REQUIRE(s.at("trades(market 1)").size() == 2);
         for (u32 interval : intervals)
            REQUIRE(s.at(std::format("candles(market 1, interval {})", interval)).size() == 1);
         REQUIRE(page.w.candles[{1, 60}].at(0).trades == 2);
         REQUIRE(s.count("carol orders(market 1)"));
         REQUIRE(s.count("alice poolShares"));
         REQUIRE(s.count("bob history(market 0)"));
         REQUIRE(page.w.people[carol.value].orders[1].at(0).claimable != 0);
      }

      std::size_t events = 0;
      const auto  step   = [&](const char* what, auto&& act)
      {
         INFO(what);
         act();
         const auto seen = f.events();
         REQUIRE(!seen.empty());
         for (const auto& e : seen)
         {
            (void)describe(e);
            page.apply(e);
         }
         events += seen.size();
         compare(f, page, what);
      };

      u64 order = 0;
      step("a claim that keeps the order", [&] { REQUIRE(f.as(carol).claim(first).succeeded()); });
      step("a bid", [&] { order = f.as(bob).place(1, bid, 799, -3, 1'000'000).returnVal(); });
      const u64 bobsBid = order;
      step("join", [&] { REQUIRE(f.as(alice).join(1, 500'000'000).succeeded()); });
      step("leave", [&] { REQUIRE(f.as(alice).leave(1, 200'000'000).succeeded()); });
      step("a second maker at a level",
           [&] { REQUIRE(f.as(alice).place(1, ask, 801, -3, 50'000).succeeded()); });
      step("a sell through the pool into the bid, the rest resting",
           [&]
           {
              const auto out =
                  f.as(carol).take(1, sell, 5'000'000, Price{799, -3}, true).returnVal();
              REQUIRE(out.order != 0);
              REQUIRE(out.base > 10'012);
              order = out.order;
           });
      const u64 carolsRest = order;
      step("a claim of a generation closed with dust",
           [&] { REQUIRE(f.as(bob).claim(bobsBid).succeeded()); });
      step("a buy from the level alone, minutes later",
           [&]
           {
              f.later(400);
              const auto out = f.as(bob).take(1, buy, 300'000, std::nullopt, false).returnVal();
              REQUIRE(out.base == 300'000);
           });
      step("a cancel of an order partly taken, the last of its level",
           [&] { REQUIRE(f.as(carol).cancel(carolsRest).succeeded()); });
      step("an order at the level that was emptied",
           [&] { REQUIRE(f.as(carol).place(1, ask, 799, -3, 20'000).succeeded()); });
      step("a second market, the same pair the other way round",
           [&]
           {
              REQUIRE(f.as(alice).create(f.quote, f.base, 4'000'000'000, 1'000'000'000).returnVal() ==
                      2);
           });
      step("a bid at a price below one",
           [&] { order = f.as(bob).place(2, bid, 1000, -12, 500'000).returnVal(); });
      const u64 lowBid = order;
      step("a sell that takes all of the bid, hours later",
           [&]
           {
              f.later(7'300);
              const auto out =
                  f.as(carol).take(2, sell, 100'000'000, Price{1000, -12}, false).returnVal();
              REQUIRE(out.order == 0);
           });
      step("a claim of a generation closed with nothing left",
           [&] { REQUIRE(f.as(bob).claim(lowBid).succeeded()); });
      step("withdraw", [&] { REQUIRE(f.as(bob).withdraw(f.base, 1'000'000).succeeded()); });
      step("deposit", [&] { f.fund(carol, f.quote, 5'000); });
      step("a buy that brings the pool to its bound",
           [&]
           {
              REQUIRE(f.as(bob).take(2, buy, 1'000'000'000, Price{1001, -12}, false).succeeded());
           });
      step("an ask at the bound",
           [&] { order = f.as(carol).place(2, ask, 1001, -12, 10'000'000).returnVal(); });
      const u64 nearlyTaken = order;
      step("a buy of all but 100 of it, a day later",
           [&]
           {
              f.later(90'000);
              const auto out = f.as(bob).take(2, buy, 9'999'900, std::nullopt, false).returnVal();
              REQUIRE(out.base == 9'999'900);
           });
      step("a place that closes the nearly empty generation first",
           [&] { REQUIRE(f.as(alice).place(2, ask, 1001, -12, 1'000'000).succeeded()); });
      step("a claim of a generation closed with something left",
           [&] { REQUIRE(f.as(carol).claim(nearlyTaken).succeeded()); });
      step("a buy whose remainder rests",
           [&]
           {
              const auto out =
                  f.as(bob).take(2, buy, 50'000'000, Price{1001, -12}, true).returnVal();
              REQUIRE(out.base == 1'000'000);
              REQUIRE(out.order != 0);
              order = out.order;
           });
      step("a cancel of an order nobody took from",
           [&] { REQUIRE(f.as(bob).cancel(order).succeeded()); });
      step("a take that only rests",
           [&]
           {
              const auto out = f.as(carol).take(1, sell, 50'000, Price{1023, 0}, true).returnVal();
              REQUIRE(out.base == 0);
              REQUIRE(out.order != 0);
           });
      step("a third market, at a price far from one",
           [&]
           {
              REQUIRE(f.as(alice).create(f.base, f.quote, 1'000'000, 2'000'000'000'000).returnVal() ==
                      3);
           });
      step("a bid that cannot buy one atom",
           [&] { order = f.as(bob).place(3, bid, 512, 11, 10'000).returnVal(); });
      step("a sell that passes it over",
           [&]
           {
              const auto out = f.as(carol).take(3, sell, 1'000, std::nullopt, false).returnVal();
              REQUIRE(out.base == 1'000);
           });
      step("a claim of an order passed over",
           [&] { REQUIRE(f.as(bob).claim(order).succeeded()); });
      step("a cancel in a level others are in",
           [&] { REQUIRE(f.as(carol).cancel(first).succeeded()); });
      step("leave, all but the least", [&] { REQUIRE(f.as(alice).leave(3, 1).succeeded()); });
      step("a buy in the first market, days later",
           [&]
           {
              f.later(200'000);
              REQUIRE(f.as(bob).take(1, buy, 1'000, std::nullopt, false).returnVal().base == 1'000);
           });
      step("two takes of one block",
           [&]
           {
              f.later(2);
              REQUIRE(f.as(carol).take(1, sell, 2'000, std::nullopt, false).succeeded());
              REQUIRE(f.as(bob).take(1, buy, 500, std::nullopt, false).succeeded());
           });
      {
         // The candles the page made of the events were of more than one
         // block, and of more than one minute, hour and day
         auto&      c    = page.w.candles;
         const auto many = [](const std::vector<QCandle>& rows)
         { return std::any_of(rows.begin(), rows.end(), [](const QCandle& r) { return r.trades > 2; }); };
         REQUIRE(c[{1, 60}].size() >= 3);
         REQUIRE(c[{1, 300}].size() >= 3);
         REQUIRE(c[{1, 86'400}].size() >= 2);
         REQUIRE(c[{2, 3'600}].size() >= 2);
         REQUIRE(c[{2, 86'400}].size() >= 2);
         REQUIRE(many(c[{1, 86'400}]));
         REQUIRE(c[{1, 60}].at(0).trades >= 2);
         // ... and every trade is in one candle of each series
         for (const auto& [key, rows] : c)
         {
            u64 count = 0;
            for (const auto& r : rows)
               count += r.trades;
            CHECK(count == page.w.trades[key.first].size());
         }
      }

      // The same answers, however small the pages they are read in
      f.t.startBlock();
      CHECK(sections(look(f, 3)) == sections(look(f)));
      std::printf("replay: %zu events applied\n", events);
   }
}  // namespace

TEST_CASE("chain: the call that opens the rows is the SDK's", "[wire]")
{
   for (auto [self, database, mode, owner] :
        {std::tuple{Trade::service, DbId::service, KvMode::readWrite, Trade::service},
         std::tuple{Trade::queryService, DbId::service, KvMode::read, Trade::service},
         std::tuple{Trade::queryService, static_cast<DbId>(Index::database), KvMode::read,
                    Trade::indexService},
         std::tuple{Trade::indexService, DbId::service, KvMode::readWrite, Trade::indexService}})
   {
      char mine[Rows::openSize];
      Rows::openAction(mine, self.value, static_cast<u32>(database), static_cast<std::uint8_t>(mode),
                       owner.value);
      const auto prefix = psio::encode(psio::key{}, owner);
      const auto act    = transactor<SystemService::Db>{self, SystemService::Db::service}.open(
          database, prefix, mode);
      CHECK(std::vector<char>(mine, mine + sizeof(mine)) == psio::to_pssz(act));
   }
}

TEST_CASE("chain: the pinned numbers and the events they send", "[chain][pinned]")
{
   Fixture    f;
   const auto alice = f.alice, bob = f.bob, carol = f.carol;
   const u32  B = f.base, Q = f.quote;
   const auto take_ = TradeNs::Kind::take;

   // What each has in the service
   u64 aliceB = 2'000'000'000, aliceQ = 200'000'000'000;
   u64 bobB = 1'000'000'000, bobQ = 1'000'000'000'000;
   u64 carolB = 1'000'000'000, carolQ = 1'000'000'000;
   f.fund(alice, B, aliceB);
   CHECK(f.told() == these({line(BalanceChanged{alice, B, aliceB}),
                            line(Activity{alice, 0, TradeNs::Kind::deposit, B, aliceB, 0, 0, 0, 0})}));
   f.fund(alice, Q, aliceQ);
   f.fund(bob, B, bobB);
   f.fund(bob, Q, bobQ);
   f.fund(carol, B, carolB);
   f.fund(carol, Q, carolQ);
   CHECK(f.holding(B) == aliceB + bobB + carolB);
   (void)f.events();

   // The pool
   u64 X = 1'000'000'000, Y = 100'000'000'000, FX = 0, FY = 0;
   const u64 T = X;
   CHECK(f.as(alice).create(B, Q, X, Y).returnVal() == 1);
   aliceB -= X;
   aliceQ -= Y;
   CHECK(f.told() ==
         these({line(MarketCreated{1, B, Q}), line(PoolChanged{1, X, Y, T, 0, 0}),
                line(BalanceChanged{alice, B, aliceB}), line(BalanceChanged{alice, Q, aliceQ}),
                line(PoolShareChanged{alice, 1, T}),
                line(Activity{alice, 1, TradeNs::Kind::create, 0, 0, X, Y, 0, 0})}));

   // A buy bounded by 801 * 2^-3 = 100.125
   auto out = f.as(bob).take(1, buy, 5'000'000, Price{801, -3}, false).returnVal();
   CHECK((out.base == 624'414 && out.quote == 62'480'414 && out.fee == 62'481 && out.order == 0));
   X -= 624'414;
   Y += 62'480'414;
   FY += 62'481;
   CHECK(X == 999'375'586);
   CHECK(Y == 100'062'480'414);
   bobB += 624'414;
   bobQ -= 62'480'414 + 62'481;
   CHECK(f.told() ==
         these({line(PoolChanged{1, X, Y, T, FX, FY}), line(BalanceChanged{bob, B, bobB}),
                line(BalanceChanged{bob, Q, bobQ}),
                line(Traded{1, buy, 624'414, 62'480'414, 62'481, 624'414, 1}),
                line(Activity{bob, 1, take_, 0, 0, 624'414, 62'480'414, 62'481, 0})}));

   // An ask level at that price, and a buy of 200,000 from it
   CHECK(f.as(carol).place(1, ask, 801, -3, 300'000).returnVal() == 1);
   carolB -= 300'000;
   CHECK(f.told() ==
         these({line(LevelChanged{1, ask, 801, -3, 0, 300'000, 300'000, 0, true}),
                line(OrderChanged{carol, 1, 1, ask, 801, -3, 0, 300'000, 0, 0, true}),
                line(BalanceChanged{carol, B, carolB}),
                line(Activity{carol, 1, TradeNs::Kind::place, 0, 0, 300'000, 0, 0, 1})}));

   out = f.as(bob).take(1, buy, 200'000, std::nullopt, false).returnVal();
   CHECK((out.base == 200'000 && out.quote == 20'025'000 && out.fee == 20'025 && out.order == 0));
   const u128 acc = (u128{20'025'000} << 64) / 300'000;
   CHECK(dec(acc) == "1231320166920112570368");
   FY += 20'025;
   bobB += 200'000;
   bobQ -= 20'025'000 + 20'025;
   CHECK(f.told() ==
         these({line(LevelChanged{1, ask, 801, -3, 0, 100'000, 300'000, acc, true}),
                line(PoolChanged{1, X, Y, T, FX, FY}), line(BalanceChanged{bob, B, bobB}),
                line(BalanceChanged{bob, Q, bobQ}),
                line(Traded{1, buy, 200'000, 20'025'000, 20'025, 0, 1}),
                line(Activity{bob, 1, take_, 0, 0, 200'000, 20'025'000, 20'025, 0})}));

   // An order of 50,000 joining afterwards gets 150,000 shares
   CHECK(f.as(alice).place(1, ask, 801, -3, 50'000).returnVal() == 2);
   aliceB -= 50'000;
   CHECK(f.told() ==
         these({line(LevelChanged{1, ask, 801, -3, 0, 150'000, 450'000, acc, true}),
                line(OrderChanged{alice, 2, 1, ask, 801, -3, 0, 150'000, acc, 0, true}),
                line(BalanceChanged{alice, B, aliceB}),
                line(Activity{alice, 1, TradeNs::Kind::place, 0, 0, 50'000, 0, 0, 2})}));

   // The first maker has earned 20,025,000; the claim pays it and keeps the
   // order, and a second claim has nothing to do
   CHECK(f.as(carol).claim(1).succeeded());
   carolQ += 20'025'000;
   CHECK(f.told() ==
         these({line(BalanceChanged{carol, Q, carolQ}),
                line(OrderChanged{carol, 1, 1, ask, 801, -3, 0, 300'000, 0, 20'025'000, true}),
                line(Activity{carol, 1, TradeNs::Kind::claim, 0, 0, 0, 20'025'000, 0, 1})}));
   CHECK(refused(f.as(carol).claim(1), "nothing done"));
   CHECK(f.told().empty());

   // A bid level at 799 * 2^-3 = 99.875 with 1,000,000: the pool is first
   // sold down to that price, so that a sell meets the level
   out = f.as(bob).take(1, sell, 100'000'000, Price{799, -3}, false).returnVal();
   CHECK((out.base != 0 && out.order == 0));
   X += out.base;
   Y -= out.quote;
   FX += out.fee;
   bobB -= out.base + out.fee;
   bobQ += out.quote;
   CHECK(f.told() ==
         these({line(PoolChanged{1, X, Y, T, FX, FY}), line(BalanceChanged{bob, B, bobB}),
                line(BalanceChanged{bob, Q, bobQ}),
                line(Traded{1, sell, out.base, out.quote, out.fee, out.base, 1}),
                line(Activity{bob, 1, take_, 0, 0, out.base, out.quote, out.fee, 0})}));

   CHECK(f.as(carol).place(1, bid, 799, -3, 1'000'000).returnVal() == 3);
   carolQ -= 1'000'000;
   CHECK(f.told() ==
         these({line(LevelChanged{1, bid, 799, -3, 0, 1'000'000, 1'000'000, 0, true}),
                line(OrderChanged{carol, 3, 1, bid, 799, -3, 0, 1'000'000, 0, 0, true}),
                line(BalanceChanged{carol, Q, carolQ}),
                line(Activity{carol, 1, TradeNs::Kind::place, 0, 0, 0, 1'000'000, 0, 3})}));

   // A sell of 5,000 into it receives 499,375
   out = f.as(bob).take(1, sell, 5'000, std::nullopt, false).returnVal();
   CHECK((out.base == 5'000 && out.quote == 499'375 && out.fee == 5 && out.order == 0));
   u128 bidAcc = (u128{5'000} << 64) / 1'000'000;
   FX += 5;
   bobB -= 5'005;
   bobQ += 499'375;
   CHECK(f.told() ==
         these({line(LevelChanged{1, bid, 799, -3, 0, 500'625, 1'000'000, bidAcc, true}),
                line(PoolChanged{1, X, Y, T, FX, FY}), line(BalanceChanged{bob, B, bobB}),
                line(BalanceChanged{bob, Q, bobQ}), line(Traded{1, sell, 5'000, 499'375, 5, 0, 1}),
                line(Activity{bob, 1, take_, 0, 0, 5'000, 499'375, 5, 0})}));

   // The level could buy at most 10,012: 5,012 more, which leaves it 52,
   // too little for one atom, and closes it
   out = f.as(bob).take(1, sell, 20'000, Price{799, -3}, false).returnVal();
   CHECK((out.base == 5'012 && out.quote == 500'573 && out.fee == 6 && out.order == 0));
   bidAcc += (u128{5'012} << 64) / 1'000'000;
   FX += 6;
   bobB -= 5'018;
   bobQ += 500'573;
   CHECK(f.told() ==
         these({line(LevelChanged{1, bid, 799, -3, 0, 52, 1'000'000, bidAcc, false}),
                line(PoolChanged{1, X, Y, T, FX, FY}), line(BalanceChanged{bob, B, bobB}),
                line(BalanceChanged{bob, Q, bobQ}), line(Traded{1, sell, 5'012, 500'573, 6, 0, 1}),
                line(Activity{bob, 1, take_, 0, 0, 5'012, 500'573, 6, 0})}));

   // Its maker claims what it bought (each fill rounded down: 10,011) and
   // the 52 the level could not spend; the order is gone
   const u64 bought = static_cast<u64>((u128{1'000'000} * bidAcc) >> 64);
   CHECK(bought == 10'011);
   CHECK(f.as(carol).claim(3).succeeded());
   carolB += bought;
   carolQ += 52;
   CHECK(f.told() ==
         these({line(BalanceChanged{carol, B, carolB}), line(BalanceChanged{carol, Q, carolQ}),
                line(OrderChanged{carol, 3, 1, bid, 799, -3, 0, 1'000'000, 0, bought, false}),
                line(Activity{carol, 1, TradeNs::Kind::claim, 0, 0, bought, 52, 0, 3})}));
   CHECK(refused(f.as(carol).claim(3), "no order"));

   // The queries say the same
   f.t.startBlock();
   f.t.startBlock();
   const World w = look(f);
   CHECK(w.market.at(1).text() == QMarket{1, B, Q, X, Y, T, FX, FY}.text());
   CHECK(w.levels.at({1, bid}).empty());
   REQUIRE(w.levels.at({1, ask}).size() == 1);
   CHECK(w.levels.at({1, ask})[0].text() == QLevel{801, -3, 0, 150'000, 450'000, acc}.text());
   CHECK(w.trades.at(1).size() == 5);
   CHECK(w.trades.at(1).back().text() ==
         QTrade{1, buy, 624'414, 62'480'414, 62'481, 624'414, 1}.text());
   CHECK(w.trades.at(1).front().text() == QTrade{1, sell, 5'012, 500'573, 6, 0, 1}.text());
   const auto& orders = w.people.at(carol.value).orders.at(1);
   REQUIRE(orders.size() == 1);
   CHECK(orders[0].text() ==
         QOrder{1, 1, ask, 801, -3, 0, 300'000, 0, 20'025'000, 100'000, 0, true}.text());
   CHECK(w.people.at(alice.value).orders.at(1).at(0).text() ==
         QOrder{2, 1, ask, 801, -3, 0, 150'000, acc, 0, 50'000, 0, true}.text());
   CHECK(w.people.at(bob.value).balances.at(0).text() == QBalance{B, bobB}.text());
   CHECK(w.people.at(bob.value).balances.at(1).text() == QBalance{Q, bobQ}.text());
   CHECK(w.people.at(alice.value).shares.at(0).text() == QShare{1, T}.text());
   // carol in market 1, newest first: claim, place, claim, place
   const auto& history = w.people.at(carol.value).history.at(1);
   REQUIRE(history.size() == 4);
   CHECK(history[0].text() ==
         QHistory{"carol", 1, TradeNs::Kind::claim, 0, 0, bought, 52, 0, 3}.text());
   CHECK(history[3].text() ==
         QHistory{"carol", 1, TradeNs::Kind::place, 0, 0, 300'000, 0, 0, 1}.text());
   CHECK(w.people.at(carol.value).history.at(0).size() == 2);
   CHECK(f.holding(B) >= booked(w, B));
   CHECK(f.holding(Q) >= booked(w, Q));

   // A bid level again, and a sell of exactly what it can buy: the take
   // ends on the leg that leaves the level 52, and closes it itself
   // (amendment 10), not a later take that passes it over
   (void)f.events();
   CHECK(f.as(carol).place(1, bid, 799, -3, 1'000'000).returnVal() == 4);
   carolQ -= 1'000'000;
   CHECK(f.told() ==
         these({line(LevelChanged{1, bid, 799, -3, 1, 1'000'000, 1'000'000, 0, true}),
                line(OrderChanged{carol, 4, 1, bid, 799, -3, 1, 1'000'000, 0, 0, true}),
                line(BalanceChanged{carol, Q, carolQ}),
                line(Activity{carol, 1, TradeNs::Kind::place, 0, 0, 0, 1'000'000, 0, 4})}));
   out = f.as(bob).take(1, sell, 10'012, std::nullopt, false).returnVal();
   CHECK((out.base == 10'012 && out.quote == 999'948 && out.fee == 11 && out.order == 0));
   const u128 lastAcc = (u128{10'012} << 64) / 1'000'000;
   FX += 11;
   bobB -= 10'023;
   bobQ += 999'948;
   CHECK(f.told() ==
         these({line(LevelChanged{1, bid, 799, -3, 1, 52, 1'000'000, lastAcc, false}),
                line(PoolChanged{1, X, Y, T, FX, FY}), line(BalanceChanged{bob, B, bobB}),
                line(BalanceChanged{bob, Q, bobQ}),
                line(Traded{1, sell, 10'012, 999'948, 11, 0, 1}),
                line(Activity{bob, 1, take_, 0, 0, 10'012, 999'948, 11, 0})}));
   f.t.startBlock();
   CHECK(list<QLevel>(f, {}, "levels", "market: 1, side: 0").empty());
   const auto left = list<QOrder>(f, carol, "orders", "market: 1");
   REQUIRE(left.size() == 2);
   CHECK(left[1].text() ==
         QOrder{4, 1, bid, 799, -3, 1, 1'000'000, 0, 0, 52, 10'011, false}.text());
}

TEST_CASE("chain: every refusal, in the order of the checks", "[chain][errors]")
{
   Fixture    f;
   const auto alice = f.alice, bob = f.bob, carol = f.carol;
   const u32  B = f.base, Q = f.quote;
   const u32  nowhere = 999'999;  // a token there is not
   const Price bad{0, 0};

   // Nothing exists yet: no market and no order come before everything else
   CHECK(refused(f.as(bob).join(9, 0), "no market"));
   CHECK(refused(f.as(bob).leave(9, 0), "no market"));
   CHECK(refused(f.as(bob).place(9, 7, 0, 0, 0), "no market"));
   CHECK(refused(f.as(bob).take(9, 7, 0, bad, false), "no market"));
   CHECK(refused(f.as(bob).cancel(9), "no order"));
   CHECK(refused(f.as(bob).claim(9), "no order"));

   // deposit, withdraw
   CHECK(refused(f.as(bob).deposit(B, 0), "zero amount"));
   CHECK(refused(f.as(bob).withdraw(B, 0), "zero amount"));
   CHECK(refused(f.as(bob).withdraw(B, 1), "insufficient balance"));
   CHECK(refused(f.as(bob).withdraw(nowhere, 1), "insufficient balance"));

   // create: same token, pool too small, insufficient balance (base, quote)
   CHECK(refused(f.as(bob).create(B, B, 0, 0), "same token"));
   CHECK(refused(f.as(bob).create(B, Q, 999'999, 1'000'000), "pool too small"));
   CHECK(refused(f.as(bob).create(B, Q, 1'000'000, 999'999), "pool too small"));
   CHECK(refused(f.as(bob).create(B, Q, 1'000'000, 1'000'000), "insufficient balance"));
   CHECK(refused(f.as(bob).create(nowhere, Q, 1'000'000, 1'000'000), "insufficient balance"));
   f.fund(bob, B, 3'000'000'000);
   CHECK(refused(f.as(bob).create(B, Q, 1'000'000, 1'000'000), "insufficient balance"));
   CHECK(refused(f.as(bob).create(B, nowhere, 1'000'000, 1'000'000), "insufficient balance"));

   // A market whose pool stands exactly at 800 * 2^-3 = 100
   f.fund(alice, B, 2'000'000'000);
   f.fund(alice, Q, 200'000'000'000);
   REQUIRE(f.as(alice).create(B, Q, 1'000'000'000, 100'000'000'000).returnVal() == 1);
   (void)f.events();
   f.t.startBlock();
   const auto before = sections(look(f));

   // join, leave
   CHECK(refused(f.as(bob).join(1, 0), "zero amount"));
   CHECK(refused(f.as(carol).join(1, 1), "insufficient balance"));
   // (bob has the base for it and not the quote)
   CHECK(refused(f.as(bob).join(1, 1'000'000'000), "insufficient balance"));
   CHECK(refused(f.as(alice).leave(1, 0), "insufficient shares"));
   CHECK(refused(f.as(bob).leave(1, 1), "insufficient shares"));
   CHECK(refused(f.as(alice).leave(1, 1'000'000'001), "insufficient shares"));
   CHECK(refused(f.as(alice).leave(1, 1'000'000'000), "pool too small"));
   CHECK(refused(f.as(alice).leave(1, 999'000'001), "pool too small"));

   // place: bad side, bad price, order too small, insufficient balance,
   // would cross
   CHECK(refused(f.as(bob).place(1, 2, 0, 0, 0), "bad side"));
   CHECK(refused(f.as(bob).place(1, bid, 511, 0, 0), "bad price"));
   CHECK(refused(f.as(bob).place(1, bid, 1024, 0, 0), "bad price"));
   CHECK(refused(f.as(bob).place(1, ask, 512, 65, 0), "bad price"));
   CHECK(refused(f.as(bob).place(1, ask, 512, -65, 0), "bad price"));
   CHECK(refused(f.as(bob).place(1, ask, 801, -3, 9'999), "order too small"));
   CHECK(refused(f.as(carol).place(1, ask, 799, -3, 10'000), "insufficient balance"));
   CHECK(refused(f.as(bob).place(1, bid, 799, -3, 10'000), "insufficient balance"));
   // (against the pool: an ask below its price, a bid above it)
   CHECK(refused(f.as(bob).place(1, ask, 799, -3, 10'000), "would cross"));
   CHECK(refused(f.as(alice).place(1, bid, 801, -3, 10'000), "would cross"));

   // take: bad side, zero amount, bad price, insufficient balance, nothing
   // done
   CHECK(refused(f.as(bob).take(1, 2, 0, bad, false), "bad side"));
   CHECK(refused(f.as(bob).take(1, buy, 0, bad, false), "zero amount"));
   CHECK(refused(f.as(bob).take(1, buy, 1, bad, false), "bad price"));
   CHECK(refused(f.as(bob).take(1, sell, 1, Price{1023, 65}, true), "bad price"));
   CHECK(refused(f.as(carol).take(1, sell, 1'000, std::nullopt, false), "insufficient balance"));
   CHECK(refused(f.as(bob).take(1, buy, 1'000, std::nullopt, false), "insufficient balance"));
   // (the limit stops it before the first leg; and a remainder too small
   // to rest is not placed)
   CHECK(refused(f.as(alice).take(1, buy, 1'000, Price{799, -3}, false), "nothing done"));
   CHECK(refused(f.as(alice).take(1, buy, 10, Price{799, -3}, true), "nothing done"));
   CHECK(refused(f.as(alice).take(1, sell, 1'000, Price{801, -3}, false), "nothing done"));

   // Not one of them changed anything or told anybody anything
   CHECK(f.told().empty());
   f.t.startBlock();
   CHECK(sections(look(f)) == before);

   // The book: at the pool's own price a bid and an ask both rest, and the
   // second of them would cross the first
   const u64 theBid = f.as(alice).place(1, bid, 800, -3, 10'000).returnVal();
   CHECK(refused(f.as(bob).place(1, ask, 800, -3, 10'000), "would cross"));
   CHECK(refused(f.as(bob).place(1, ask, 799, -3, 10'000), "would cross"));
   CHECK(f.as(alice).cancel(theBid).succeeded());
   const u64 theAsk = f.as(bob).place(1, ask, 800, -3, 10'000).returnVal();
   CHECK(refused(f.as(alice).place(1, bid, 800, -3, 10'000), "would cross"));

   // cancel, claim: no order, not owner, nothing done
   CHECK(refused(f.as(alice).cancel(theBid), "no order"));
   CHECK(refused(f.as(alice).cancel(theAsk), "not owner"));
   CHECK(refused(f.as(alice).claim(theAsk), "not owner"));
   CHECK(refused(f.as(bob).claim(theAsk), "nothing done"));

   // overflow: an ask at the highest price there is, behind a pool that
   // gives out; the quote of five atoms of it does not fit
   f.fund(bob, Q, 10'000'000'000);
   REQUIRE(f.as(alice).create(B, Q, 2'000'000, 2'000'000).returnVal() == 2);
   CHECK(f.as(alice).place(2, ask, 1023, 64, 10'000).succeeded());
   CHECK(refused(f.as(bob).take(2, buy, 1'000'005, std::nullopt, false), "overflow"));
   // (up to the pool's end it trades)
   const auto out = f.as(bob).take(2, buy, 1'000'005, Price{1023, 0}, false).returnVal();
   CHECK((out.base == 1'000'000 && out.quote == 2'000'000 && out.fee == 2'000));
}

TEST_CASE("chain: deposits and withdrawals, and the token service", "[chain][tokens]")
{
   Fixture    f;
   const auto alice = f.alice, bob = f.bob;
   const u32  B     = f.base;
   const u64  start = f.outside(bob, B);

   // Nothing set aside: the token service refuses, in its own words
   CHECK(!f.as(bob).deposit(B, 100).succeeded());
   CHECK(f.holding(B) == 0);

   // 150 set aside, 100 deposited: exactly 100 is pulled
   f.setAside(bob, B, 150);
   CHECK(f.outside(bob, B) == start - 150);
   CHECK(f.as(bob).deposit(B, 100).succeeded());
   CHECK(f.told() == these({line(BalanceChanged{bob, B, 100}),
                            line(Activity{bob, 0, TradeNs::Kind::deposit, B, 100, 0, 0, 0, 0})}));
   CHECK(f.aside(bob, B) == 50);
   CHECK(f.holding(B) == 100);
   // Nobody else's deposit reaches what bob set aside, and bob's own not
   // more than is there
   CHECK(!f.as(alice).deposit(B, 50).succeeded());
   CHECK(!f.as(bob).deposit(B, 51).succeeded());
   CHECK(f.aside(bob, B) == 50);
   CHECK(f.holding(B) == 100);
   // What was not deposited is still bob's: it takes it back
   CHECK(f.t.from(bob)
             .to<Tokens>()
             .transfer(B, f.asideOf(bob), TokensAddress::own(bob), Quantity{u64{50}}, Memo{""},
                       std::vector<std::uint8_t>{}, std::uint8_t{0}, std::uint8_t{0})
             .succeeded());
   CHECK(f.outside(bob, B) == start - 100);

   // A withdrawal lands in the account's own balance
   CHECK(refused(f.as(bob).withdraw(B, 101), "insufficient balance"));
   CHECK(refused(f.as(alice).withdraw(B, 1), "insufficient balance"));
   CHECK(f.as(bob).withdraw(B, 40).succeeded());
   CHECK(f.told() == these({line(BalanceChanged{bob, B, 60}),
                            line(Activity{bob, 0, TradeNs::Kind::withdraw, B, 40, 0, 0, 0, 0})}));
   CHECK(f.outside(bob, B) == start - 60);
   CHECK(f.holding(B) == 60);
   // ... and the last of it leaves no balance behind
   CHECK(f.as(bob).withdraw(B, 60).succeeded());
   CHECK(f.told() == these({line(BalanceChanged{bob, B, 0}),
                            line(Activity{bob, 0, TradeNs::Kind::withdraw, B, 60, 0, 0, 0, 0})}));
   CHECK(f.holding(B) == 0);
   f.t.startBlock();
   const World w = look(f);
   CHECK(w.people.at(bob.value).balances.empty());
   // newest first
   const auto& history = w.people.at(bob.value).history.at(0);
   REQUIRE(history.size() == 3);
   CHECK(history[0].text() == QHistory{"bob", 0, TradeNs::Kind::withdraw, B, 60, 0, 0, 0, 0}.text());
   CHECK(history[2].text() == QHistory{"bob", 0, TradeNs::Kind::deposit, B, 100, 0, 0, 0, 0}.text());
}

TEST_CASE("chain: what is refused for who asks", "[chain][senders]")
{
   Fixture    f;
   const auto alice = f.alice, bob = f.bob;
   f.fund(alice, f.base, 2'000'000'000);
   f.fund(alice, f.quote, 200'000'000'000);
   f.fund(bob, f.quote, 1'000'000);
   REQUIRE(f.as(alice).create(f.base, f.quote, 1'000'000'000, 100'000'000'000).returnVal() == 1);
   const u64 order = f.as(bob).place(1, bid, 799, -3, 500'000).returnVal();

   // An order is its owner's
   CHECK(refused(f.as(alice).cancel(order), "not owner"));
   CHECK(refused(f.as(alice).claim(order), "not owner"));

   // The personal half of the queries is for the one who is signed in
   f.t.startBlock();
   f.t.startBlock();
   for (std::string_view inner :
        {"balances { edges { node { token amount } } }",
         "orders(market: 1) { edges { node { id remaining } } }",
         "poolShares { edges { node { market shares } } }",
         "history(market: 1) { edges { node { kind order } } }"})
   {
      const auto text = std::format("{{ me(user: \"bob\") {{ {} }} }}", inner);
      INFO(text);
      const auto mine = f.queryAs(bob, text);
      CHECK(!contains(mine, "errors"));
      CHECK(contains(mine, "\"edges\""));
      for (const auto& reply : {f.queryAs(alice, text), f.query(text)})
      {
         INFO(reply);
         CHECK(contains(reply, "permission denied"));
         CHECK(!contains(reply, "\"edges\""));
      }
   }
   // The public half does not look at who asks
   const std::string_view everybody =
       "{ public { levels(market: 1, side: 0) { edges { node { m x remaining } } } } }";
   CHECK(f.query(everybody) == f.queryAs(alice, everybody));
   CHECK(contains(f.query(everybody), "500000"));

   // The index service takes no action from anybody: only the node's
   // index requests reach it
   const Action act{.sender  = alice,
                    .service = Trade::indexService,
                    .method  = MethodNumber{"index"},
                    .rawData = {}};
   const auto trace = f.t.pushTransaction(f.t.makeTransaction({act}));
   REQUIRE(trace.error);
   CHECK(contains(*trace.error, "trade+2 takes no actions"));
}

TEST_CASE("chain: a page is at most 100 rows, and pages follow one another", "[chain][pages]")
{
   Fixture    f;
   const auto alice = f.alice;
   f.fund(alice, f.base, 2'000'000'000);
   f.fund(alice, f.quote, 200'000'000'000);
   REQUIRE(f.as(alice).create(f.base, f.quote, 1'000'000'000, 100'000'000'000).returnVal() == 1);
   // 103 asks at 103 prices above the pool's
   for (u32 i = 0; i < 103; ++i)
      REQUIRE(f.as(alice).place(1, ask, static_cast<std::uint16_t>(801 + i), -3, 10'000).succeeded());
   f.t.startBlock();
   f.t.startBlock();

   const auto levels = list<QLevel>(f, {}, "levels", "market: 1, side: 1");
   REQUIRE(levels.size() == 103);
   for (u32 i = 0; i < 103; ++i)
      CHECK(levels[i].m == 801 + i);  // the best price first
   const auto orders = list<QOrder>(f, alice, "orders", "market: 1");
   REQUIRE(orders.size() == 103);
   for (u32 i = 0; i < 103; ++i)
      CHECK(orders[i].id == i + 1);  // the oldest first
   const auto history = list<QHistory>(f, alice, "history", "market: 1");
   REQUIRE(history.size() == 104);
   CHECK(history.front().order == 103);  // the newest first
   CHECK(history.back().kind == TradeNs::Kind::create);

   const auto count = [&](std::string_view args) -> std::pair<std::size_t, bool>
   {
      const Json doc = answer(f.query(std::format(
          "{{ public {{ levels(market: 1, side: 1{}) {{ edges {{ cursor }} pageInfo {{ hasNextPage }} }} }} }}",
          args)));
      const Json& conn = member(member(member(doc, "data"), "public"), "levels");
      return {member(conn, "edges").as_array()->size(), flag(member(conn, "pageInfo"), "hasNextPage")};
   };
   CHECK(count("") == std::pair{std::size_t{100}, true});
   CHECK(count(", first: 1000") == std::pair{std::size_t{100}, true});
   CHECK(count(", first: 103") == std::pair{std::size_t{100}, true});
   CHECK(count(", first: 0") == std::pair{std::size_t{0}, true});
   CHECK(count(", first: 5") == std::pair{std::size_t{5}, true});
   // What is not a page is an error
   for (std::string_view args : {", first: -1", ", after: \"zz\"", ", after: \"00\""})
   {
      const auto reply = f.query(std::format(
          "{{ public {{ levels(market: 1, side: 1{}) {{ edges {{ cursor }} }} }} }}", args));
      INFO(reply);
      CHECK(contains(reply, "errors"));
   }
   // A side there is not has no levels
   CHECK(list<QLevel>(f, {}, "levels", "market: 1, side: 2").empty());
   CHECK(list<QLevel>(f, {}, "levels", "market: 7, side: 1").empty());
   // A market nobody took in has no candles, and neither has no market
   for (u32 interval : intervals)
      for (u32 market : {1u, 7u, 0u})
         CHECK(list<QCandle>(f, {}, "candles", std::format("market: {}, interval: {}", market, interval))
                   .empty());
   CHECK(contains(f.query("{ public { market(id: 7) { id } } }"), "null"));

   // Pages of seven say the same as pages of a hundred
   CHECK(sections(look(f, 7)) == sections(look(f)));
}

TEST_CASE("chain: a page follows every query by the events alone", "[chain][replay]")
{
   Fixture f;
   replay(f);
}

TEST_CASE("chain: the same, the index rows read by the rule in db", "[chain][designed]")
{
   if (!present(dbWithTheRule))
   {
      WARN(dbWithTheRule << " is not here: not run");
      return;
   }
   Fixture f{true};
   replay(f);
}

// ── what an action costs (not a test: run with "[bench]") ─────────────────

namespace
{
   const ActionTrace* find(const ActionTrace& a, AccountNumber service)
   {
      if (a.action.service == service)
         return &a;
      for (const auto& in : a.innerTraces)
         if (const auto* inner = std::get_if<ActionTrace>(&in.inner))
            if (const auto* found = find(*inner, service))
               return found;
      return nullptr;
   }
   void tree(const ActionTrace& a, int depth)
   {
      std::printf("%*s%s.%s %lld ns\n", depth * 2, "", a.action.service.str().c_str(),
                  a.action.method.str().c_str(), static_cast<long long>(a.totalTime.count()));
      for (const auto& in : a.innerTraces)
         if (const auto* inner = std::get_if<ActionTrace>(&in.inner))
            tree(*inner, depth + 1);
   }
   struct Times
   {
      std::vector<long long> whole, mine, opening;
      void add(const TransactionTrace& t)
      {
         REQUIRE(!t.error);
         long long all = 0;
         for (const auto& a : t.actionTraces)
         {
            all += a.totalTime.count();
            if (const auto* own = find(a, Trade::service))
            {
               mine.push_back(own->totalTime.count());
               if (const auto* db = find(*own, SystemService::Db::service))
                  opening.push_back(db->totalTime.count());
            }
         }
         whole.push_back(all);
      }
      static long long at(std::vector<long long> v, unsigned percent)
      {
         if (v.empty())
            return 0;
         std::sort(v.begin(), v.end());
         return v[(v.size() - 1) * percent / 100];
      }
      void print(const char* what) const
      {
         std::printf("bench %-34s n %4zu  transaction %7lld ns (99%%: %7lld)  trade %7lld ns  of it db.open %6lld ns\n",
                     what, whole.size(), at(whole, 50), at(whole, 99), at(mine, 50), at(opening, 50));
      }
   };
}  // namespace

TEST_CASE("bench: what an action costs", "[.bench]")
{
   Fixture    f;
   const auto alice = f.alice, bob = f.bob, carol = f.carol;
   for (auto a : {alice, bob, carol})
   {
      f.fund(a, f.base, u64{1} << 57);
      f.fund(a, f.quote, u64{1} << 57);
   }
   REQUIRE(f.as(alice).create(f.base, f.quote, 1'000'000'000'000, 100'000'000'000'000).returnVal() == 1);
   const int n = 200;

   {
      Times buys, sells;
      for (int i = 0; i < n; ++i)
      {
         buys.add(f.as(bob).take(1, buy, 1'000'000, std::nullopt, false).trace());
         sells.add(f.as(bob).take(1, sell, 1'000'000, std::nullopt, false).trace());
      }
      buys.print("buy, pool alone, empty book");
      sells.print("sell, pool alone, empty book");
      tree(f.as(bob).take(1, buy, 1'000'000, std::nullopt, false).trace().actionTraces.at(0), 0);
   }
   // A book: 40 asks above and 40 bids below, far enough not to be met
   for (u32 i = 0; i < 40; ++i)
   {
      REQUIRE(f.as(carol).place(1, ask, static_cast<std::uint16_t>(900 + i), -3, 1'000'000).succeeded());
      REQUIRE(f.as(carol).place(1, bid, static_cast<std::uint16_t>(700 - i), -3, 100'000'000).succeeded());
   }
   {
      Times buys, sells;
      for (int i = 0; i < n; ++i)
      {
         buys.add(f.as(bob).take(1, buy, 1'000'000, std::nullopt, false).trace());
         sells.add(f.as(bob).take(1, sell, 1'000'000, std::nullopt, false).trace());
      }
      buys.print("buy, pool alone, a book behind");
      sells.print("sell, pool alone, a book behind");
   }
   {
      Times places, claims, cancels;
      std::vector<u64> orders;
      for (int i = 0; i < n; ++i)
      {
         auto r = f.as(carol).place(1, ask, static_cast<std::uint16_t>(900 + i % 40), -3, 1'000'000);
         places.add(r.trace());
         orders.push_back(r.returnVal());
      }
      for (u64 id : orders)
         cancels.add(f.as(carol).cancel(id).trace());
      places.print("place");
      cancels.print("cancel");
   }
   // Takes through levels: k asks just above the pool, each reached by a
   // pool leg
   for (unsigned levels : {1u, 4u, 16u})
   {
      Times buys;
      for (int i = 0; i < 30; ++i)
      {
         // the pool's price now, on the grid: asks one step apart above it
         const World w  = look(f);
         const auto& mk = w.market.at(1);
         u32 m = 512;
         int x = -64;
         // the lowest price above poolQuote / poolBase
         for (x = -20; x <= 20; ++x)
         {
            bool found = false;
            for (m = 512; m <= 1023; ++m)
            {
               const long double p = static_cast<long double>(m) * std::pow(2.0L, x);
               if (p * mk.poolBase > static_cast<long double>(mk.poolQuote) * 1.0005L)
               {
                  found = true;
                  break;
               }
            }
            if (found)
               break;
         }
         u64 total = 0;
         std::vector<u64> ids;
         for (unsigned k = 0; k < levels; ++k)
         {
            u32 mk_ = m + k;
            int xk  = x;
            if (mk_ > 1023)
            {
               mk_ = 512 + (mk_ - 1024) / 2;
               xk += 1;
            }
            auto r = f.as(carol).place(1, ask, static_cast<std::uint16_t>(mk_), static_cast<std::int8_t>(xk), 1'000'000);
            if (!r.succeeded())
               continue;
            ids.push_back(r.returnVal());
            total += 1'000'000;
         }
         // Enough to take every one of them and what of the pool lies between
         auto r = f.as(bob).take(1, buy, total + mk.poolBase / 20, std::nullopt, false);
         buys.add(r.trace());
         if (i == 0)
            std::printf("bench   levels %u: traded base %llu\n", levels,
                        static_cast<unsigned long long>(r.returnVal().base));
         for (u64 id : ids)
            (void)f.as(carol).claim(id);
         // back down
         (void)f.as(bob).take(1, sell, mk.poolBase / 20, std::nullopt, false);
      }
      buys.print(std::format("buy through {} levels", levels).c_str());
   }
}

// ── the index service, asked by others and measured ───────────────────────

namespace
{
   constexpr const char* probe = "TradeProbe.wasm";

   Action ask_(Fixture& f, AccountNumber service, u64 gas, AccountNumber account, u32 market, bool trade)
   {
      return transactor<TradeProbe>{f.alice, service}.request(gas, account.value, market, trade);
   }
   /// ... with a trade of this base and this quote
   Action priced_(Fixture& f, AccountNumber service, u64 gas, AccountNumber account, u32 market, u64 base,
                  u64 quote)
   {
      return transactor<TradeProbe>{f.alice, service}.priced(gas, account.value, market, base, quote);
   }
   std::vector<QCandle> candlesOf(Fixture& f, u32 market, u32 interval, int pageSize = 100)
   {
      return list<QCandle>(f, {}, "candles", std::format("market: {}, interval: {}", market, interval),
                           pageSize);
   }
   std::vector<std::string> texts(const std::vector<QCandle>& rows)
   {
      std::vector<std::string> out;
      for (const auto& r : rows)
         out.push_back(r.text());
      return out;
   }
}  // namespace

TEST_CASE("chain: the index service keeps nothing that trade did not ask for", "[chain][senders]")
{
   if (!present(probe))
   {
      WARN(probe << " is not here: not run");
      return;
   }
   Fixture f;
   f.fund(f.alice, f.base, 2'000'000'000);
   f.fund(f.alice, f.quote, 200'000'000'000);
   REQUIRE(f.as(f.alice).create(f.base, f.quote, 1'000'000'000, 100'000'000'000).returnVal() == 1);
   REQUIRE(f.as(f.alice).take(1, buy, 1'000, std::nullopt, false).succeeded());
   // Another service makes requests shaped as trade's own are, in alice's
   // name: with a trade and without
   const AccountNumber other{"mallory"};
   f.install(other, probe);
   f.t.startBlock();
   f.t.startBlock();
   const auto before = sections(look(f));
   REQUIRE(before.at("trades(market 1)").size() == 1);
   REQUIRE(before.at("alice history(market 1)").size() == 2);
   REQUIRE(show(false, f.t.pushTransaction(f.t.makeTransaction(
                           {ask_(f, other, 1'000'000, f.alice, 1, true),
                            ask_(f, other, 1'000'000, f.alice, 1, false),
                            ask_(f, other, 1'000'000, f.bob, 1, true)}))) == "");
   // ... and trade's own go on being kept in the same blocks
   REQUIRE(f.as(f.alice).take(1, buy, 1'000, std::nullopt, false).succeeded());
   f.t.startBlock();
   f.t.startBlock();
   const World now   = look(f);
   const auto  after = sections(now);
   CHECK(after.at("trades(market 1)").size() == 2);
   CHECK(after.at("alice history(market 1)").size() == 3);
   CHECK(after.count("bob history(market 1)") == 0);
   // ... and the candles are of trade's two takes, at the pool's price
   for (u32 interval : intervals)
   {
      u64 kept = 0;
      for (const auto& c : now.candles.at({1, interval}))
      {
         kept += c.trades;
         CHECK(c.lowQuote > c.lowBase * 50);
      }
      CHECK(kept == 2);
   }
}

// ── candles (amendment 11) ────────────────────────────────────────────────

namespace
{
   /// The one error of a reply
   std::string errorOf(const std::string& body)
   {
      INFO(body);
      const Json  doc    = psio::from_ijson<Json>(body);
      const Json* errors = doc.find("errors");
      REQUIRE(errors);
      const auto* all = errors->as_array();
      REQUIRE((all && all->size() == 1));
      const auto* message = member(all->at(0), "message").as_string();
      REQUIRE(message);
      return *message;
   }
}  // namespace

// The stand-in is installed as `trade`: the tests say what was traded, in
// which block and of what time, and the candles are worked out by hand.
TEST_CASE("chain: the candles of trades, block by block", "[chain][candles]")
{
   if (!present(probe))
   {
      WARN(probe << " is not here: not run");
      return;
   }
   Fixture            f{false, probe};
   const std::int64_t usec = 1'000'000;
   // A day that has not begun: every time below is in seconds from it
   const std::int64_t day   = (f.headTime() / usec / 86'400 + 2) * 86'400;
   u64                nonce = 0;
   const auto         trade = [&](u32 market, u64 base, u64 quote)
   { return priced_(f, Trade::service, 1'000'000, f.alice, market, base, quote); };
   const auto push = [&](std::vector<Action> actions)
   {
      // (no two transactions are the same)
      actions.push_back(transactor<TradeProbe>{f.alice, Trade::service}.idle(++nonce, 0, 0, false));
      REQUIRE(show(false, f.t.pushTransaction(f.t.makeTransaction(std::move(actions)))) == "");
   };
   const auto at = [&](std::int64_t seconds, std::int64_t micro = 0)
   { f.blockAt((day + seconds) * usec + micro); };
   const auto candle = [&](std::int64_t start, u64 oq, u64 ob, u64 hq, u64 hb, u64 lq, u64 lb, u64 cq,
                           u64 cb, u64 vb, u64 vq, u32 n)
   { return QCandle{static_cast<u32>(day + start), oq, ob, hq, hb, lq, lb, cq, cb, vb, vq, n}.text(); };
   /// A candle of one trade
   const auto one = [&](std::int64_t start, u64 base, u64 quote)
   { return candle(start, quote, base, quote, base, quote, base, quote, base, base, quote, 1); };
   const auto read = [&](u32 market, u32 interval) { return texts(candlesOf(f, market, interval)); };
   using Lines     = std::vector<std::string>;

   // 00:59:00, one block: two transactions, and among the trades of the
   // first market one of the second. Prices 2, 3, 3, 1, 1, 2.5: the high
   // and the low are of the earlier of two equal prices.
   at(3'540);
   push({trade(1, 100, 200), trade(2, 1, 1'000), trade(1, 3, 9)});
   push({trade(1, 2, 6), trade(1, 7, 7), trade(1, 5, 5), trade(1, 4, 10)});
   // The last microsecond of that minute, of its five minutes and its hour
   at(3'599, 999'999);
   push({trade(1, 1, 10)});
   // ... and the first of the next. (The tester's own transaction of a
   // block is the same for two times that round up to one second, so no
   // block of 01:00:00 itself can follow: a day begins on its second
   // below.)
   at(3'600, 1);
   push({trade(1, 10, 1), trade(2, 2, 1'000)});
   REQUIRE(f.timeOf(f.t.kvGet<StatusRow>(StatusRow::db, statusKey()).value().head.value().header.blockNum) ==
           (day + 3'599) * usec + 999'999);
   f.t.startBlock();
   f.t.startBlock();
   {
      const auto seven = [&](std::int64_t start) { return candle(start, 200, 100, 10, 1, 7, 7, 10, 1, 122, 247, 7); };
      CHECK(read(1, 60) == Lines{one(3'600, 10, 1), seven(3'540)});
      CHECK(read(1, 300) == Lines{one(3'600, 10, 1), seven(3'300)});
      CHECK(read(1, 3'600) == Lines{one(3'600, 10, 1), seven(0)});
      CHECK(read(1, 86'400) == Lines{candle(0, 200, 100, 10, 1, 1, 10, 1, 10, 132, 248, 8)});
      CHECK(read(2, 60) == Lines{one(3'600, 2, 1'000), one(3'540, 1, 1'000)});
      CHECK(read(2, 300) == Lines{one(3'600, 2, 1'000), one(3'300, 1, 1'000)});
      CHECK(read(2, 3'600) == Lines{one(3'600, 2, 1'000), one(0, 1, 1'000)});
      CHECK(read(2, 86'400) == Lines{candle(0, 1'000, 1, 1'000, 1, 1'000, 2, 1'000, 2, 3, 2'000, 2)});
   }
   // Later in that hour: its candle and the day's are brought up to date
   // where they are. Then the last second of the next day, and the first
   // of the day after: the minutes, hours and the day between have none.
   at(7'000);
   push({trade(1, 6, 12)});
   at(2 * 86'400 - 1);
   push({trade(1, 8, 8)});
   at(2 * 86'400);
   push({trade(1, 9, 18)});
   // A request without a trade is in no candle
   push({ask_(f, Trade::service, 1'000'000, f.alice, 4, false)});
   f.t.startBlock();
   f.t.startBlock();
   {
      const auto seven = [&](std::int64_t start) { return candle(start, 200, 100, 10, 1, 7, 7, 10, 1, 122, 247, 7); };
      CHECK(read(1, 60) == Lines{one(172'800, 9, 18), one(172'740, 8, 8), one(6'960, 6, 12), one(3'600, 10, 1),
                                 seven(3'540)});
      CHECK(read(1, 300) == Lines{one(172'800, 9, 18), one(172'500, 8, 8), one(6'900, 6, 12), one(3'600, 10, 1),
                                  seven(3'300)});
      CHECK(read(1, 3'600) == Lines{one(172'800, 9, 18), one(169'200, 8, 8),
                                    candle(3'600, 1, 10, 12, 6, 1, 10, 12, 6, 16, 13, 2), seven(0)});
      CHECK(read(1, 86'400) == Lines{one(172'800, 9, 18), one(86'400, 8, 8),
                                     candle(0, 200, 100, 10, 1, 1, 10, 12, 6, 138, 260, 9)});
      CHECK(read(2, 86'400) == Lines{candle(0, 1'000, 1, 1'000, 1, 1'000, 2, 1'000, 2, 3, 2'000, 2)});
      for (u32 interval : intervals)
      {
         CHECK(read(4, interval).empty());
         CHECK(read(77, interval).empty());
      }
      CHECK(list<QHistory>(f, f.alice, "history", "market: 4").size() == 1);
   }

   // Prices that only the whole products tell apart: (2^62 + 1) / 2^62 is
   // below 2^62 / (2^62 - 1) by one part in 2^124. In one order, and a
   // minute later in the other; then amounts that fill the volumes.
   const u64 q = u64{1} << 62, most = ~u64{0};
   at(3 * 86'400);
   push({trade(3, q, q + 1), trade(3, q - 1, q)});
   at(3 * 86'400 + 60);
   push({trade(3, q - 1, q), trade(3, q, q + 1)});
   at(3 * 86'400 + 120);
   push({trade(3, most, 1)});
   f.t.startBlock();
   f.t.startBlock();
   CHECK(read(3, 60) == Lines{one(259'320, most, 1),
                              candle(259'260, q, q - 1, q, q - 1, q + 1, q, q + 1, q, 2 * q - 1, 2 * q + 1, 2),
                              candle(259'200, q + 1, q, q, q - 1, q + 1, q, q, q - 1, 2 * q - 1, 2 * q + 1, 2)});
   CHECK(read(3, 86'400) == Lines{candle(259'200, q + 1, q, q, q - 1, 1, most, 1, most, most, most, 5)});
}

TEST_CASE("chain: candles in pages, and what is no interval", "[chain][candles][pages]")
{
   if (!present(probe))
   {
      WARN(probe << " is not here: not run");
      return;
   }
   Fixture            f{false, probe};
   const std::int64_t usec = 1'000'000;
   const std::int64_t day  = (f.headTime() / usec / 86'400 + 2) * 86'400;
   // 103 minutes from the beginning of a day, a trade in each
   for (u32 i = 0; i < 103; ++i)
   {
      f.blockAt((day + 60 * i) * usec);
      REQUIRE(show(false, f.t.pushTransaction(f.t.makeTransaction(
                              {priced_(f, Trade::service, 1'000'000, f.alice, 9, 1 + i, 1'000)}))) == "");
   }
   f.t.startBlock();
   f.t.startBlock();
   const auto minutes = candlesOf(f, 9, 60);
   REQUIRE(minutes.size() == 103);
   for (u32 i = 0; i < 103; ++i)
   {
      // the newest first
      CHECK(minutes[i].start == day + 60 * (102 - i));
      CHECK(minutes[i].volumeBase == 103 - i);
      CHECK(minutes[i].trades == 1);
   }
   const auto fives = candlesOf(f, 9, 300);
   REQUIRE(fives.size() == 21);
   CHECK((fives[0].start == day + 6'000 && fives[0].trades == 3 && fives[0].volumeBase == 101 + 102 + 103));
   for (u32 i = 1; i < 21; ++i)
      CHECK((fives[i].start == day + 300 * (20 - i) && fives[i].trades == 5));
   const auto hours = candlesOf(f, 9, 3'600);
   REQUIRE(hours.size() == 2);
   CHECK((hours[0].start == day + 3'600 && hours[0].trades == 43 && hours[1].start == day && hours[1].trades == 60));
   CHECK(texts(candlesOf(f, 9, 86'400)) ==
         std::vector<std::string>{
             QCandle{static_cast<u32>(day), 1'000, 1, 1'000, 1, 1'000, 103, 1'000, 103, 5'356, 103'000, 103}.text()});
   // Pages of seven say the same as pages of a hundred
   for (u32 interval : intervals)
      CHECK(texts(candlesOf(f, 9, interval, 7)) == texts(candlesOf(f, 9, interval)));

   const auto count = [&](u32 interval, std::string_view args) -> std::pair<std::size_t, bool>
   {
      const Json doc = answer(f.query(std::format(
          "{{ public {{ candles(market: 9, interval: {}{}) {{ edges {{ cursor }} pageInfo {{ hasNextPage }} }} }} }}",
          interval, args)));
      const Json& conn = member(member(member(doc, "data"), "public"), "candles");
      return {member(conn, "edges").as_array()->size(), flag(member(conn, "pageInfo"), "hasNextPage")};
   };
   CHECK(count(60, "") == std::pair{std::size_t{100}, true});
   CHECK(count(60, ", first: 1000") == std::pair{std::size_t{100}, true});
   CHECK(count(60, ", first: 103") == std::pair{std::size_t{100}, true});
   CHECK(count(60, ", first: 0") == std::pair{std::size_t{0}, true});
   CHECK(count(60, ", first: 5") == std::pair{std::size_t{5}, true});
   CHECK(count(300, "") == std::pair{std::size_t{21}, false});
   CHECK(count(3'600, ", first: 2") == std::pair{std::size_t{2}, false});
   CHECK(count(3'600, ", first: 1") == std::pair{std::size_t{1}, true});
   CHECK(count(86'400, "") == std::pair{std::size_t{1}, false});
   // What is not a page is an error
   for (std::string_view args : {", first: -1", ", after: \"zz\"", ", after: \"00\""})
   {
      const auto reply = f.query(std::format(
          "{{ public {{ candles(market: 9, interval: 60{}) {{ edges {{ cursor }} }} }} }}", args));
      INFO(reply);
      CHECK(contains(reply, "errors"));
   }
   // ... and what is none of the four intervals is refused in these words
   for (std::string_view interval : {"0", "1", "59", "61", "120", "299", "301", "3599", "3601", "86399", "86401",
                                     "604800", "4294967295"})
   {
      INFO("interval " << interval);
      CHECK(errorOf(f.query(std::format(
                "{{ public {{ candles(market: 9, interval: {}) {{ edges {{ node {{ start }} }} }} }} }}",
                interval))) == "bad interval");
      CHECK(errorOf(f.query(std::format(
                "{{ public {{ candles(market: 9, interval: {}, first: 0) {{ pageInfo {{ hasNextPage }} }} }} }}",
                interval))) == "bad interval");
   }
}

// The rule as the tests have it (`enter`), against the index service: blocks
// seconds, minutes, hours and days apart, some at a time that is no whole
// second, each of a few transactions of a few trades in three markets, of
// amounts small, large, and next to one another.
TEST_CASE("chain: the candles of many trades are the rule's", "[chain][candles]")
{
   if (!present(probe))
   {
      WARN(probe << " is not here: not run");
      return;
   }
   Fixture    f{false, probe};
   u64        state = 20261212;
   const auto next  = [&]
   {
      state += 0x9e3779b97f4a7c15ull;
      u64 z = state;
      z     = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ull;
      z     = (z ^ (z >> 27)) * 0x94d049bb133111ebull;
      return z ^ (z >> 31);
   };
   const u64  most   = ~u64{0};
   const auto amount = [&]() -> u64
   {
      switch (next() % 8)
      {
         case 0:
            return next() % 4;
         case 1:
            return 1 + next() % 20;
         case 2:
            return 1'000 * (1 + next() % 5);
         case 3:
            return (u64{1} << 62) - 1 + next() % 3;
         case 4:
            return most - next() % 2;
         case 5:
            return u64{1} << (next() % 64);
         default:
            return next();
      }
   };
   static constexpr std::int64_t gaps[] = {1,   1,   3,     7,     59,     60,     61,
                                           299, 300, 3'000, 3'601, 50'000, 86'400, 200'000};
   std::map<std::pair<u32, u32>, std::vector<QCandle>> want;
   std::int64_t now   = (f.headTime() / 60'000'000 + 2) * 60'000'000;
   u64          nonce = 0;
   unsigned     trades = 0;
   for (int block = 0; block < 160; ++block)
   {
      // (A time that is no whole second only after three seconds or more:
      // the tester's own transaction of a block is the same for two times
      // that round up to one second.)
      const std::int64_t gap = gaps[next() % std::size(gaps)];
      if (gap == 1)
         now += 1'000'000;
      else
         now = (now / 1'000'000 + gap) * 1'000'000 +
               (next() % 3 == 0 ? static_cast<std::int64_t>(next() % 1'000'000) : 0);
      f.blockAt(now);
      for (u64 tx = 1 + next() % 3; tx-- > 0;)
      {
         std::vector<Action> actions;
         for (u64 n = 1 + next() % 4; n-- > 0;)
         {
            const u32 market = 11 + static_cast<u32>(next() % 3);
            const u64 base = amount(), quote = amount();
            actions.push_back(priced_(f, Trade::service, 1'000'000, f.alice, market, base, quote));
            for (u32 interval : intervals)
               enter(want[{market, interval}], interval, now, base, quote);
            ++trades;
         }
         actions.push_back(transactor<TradeProbe>{f.alice, Trade::service}.idle(++nonce, 0, 0, false));
         REQUIRE(show(false, f.t.pushTransaction(f.t.makeTransaction(std::move(actions)))) == "");
      }
   }
   REQUIRE(f.timeOf(f.t.kvGet<StatusRow>(StatusRow::db, statusKey()).value().head.value().header.blockNum) < now);
   f.t.startBlock();
   f.t.startBlock();
   REQUIRE(want.size() == 12);
   std::size_t rows = 0, busy = 0;
   for (const auto& [key, model] : want)
   {
      INFO("market " << key.first << ", interval " << key.second);
      CHECK(texts(candlesOf(f, key.first, key.second)) == texts(model));
      if (key.second == 300)
         CHECK(texts(candlesOf(f, key.first, key.second, 7)) == texts(model));
      rows += model.size();
      for (const auto& c : model)
         busy += c.trades > 1;
   }
   std::printf("candles: %u trades in 160 blocks: %zu candles, %zu of them of more than one trade\n", trades, rows,
               busy);
   CHECK(busy >= 100);
}

TEST_CASE("chain: what an index request needs, and what trade states", "[chain][gas]")
{
   if (!present(probe))
   {
      WARN(probe << " is not here: not run");
      return;
   }
   // The stand-in is installed as `trade`, so what it asks for is kept
   Fixture f{false, probe};
   u32     market = 1000;
   // What a trade finds of its four candles: none of them, or all four,
   // and it is their new high, their new low, neither, or the amounts
   // that fill the volumes
   enum Into
   {
      fresh,
      high,
      low,
      within,
      full
   };
   const u64 most = ~u64{0};
   // Whether a request that states this much is indexed. `first`: it is
   // the first of its block, which opens the rows
   const auto indexed = [&](u64 gas, bool trade, bool first, Into into)
   {
      ++market;
      // The trade before it, that makes the candles: of the same block, or
      // of the block before in the same minute
      const bool          before = trade && into != fresh;
      const u64           b0     = into == full ? most : 10, q0 = into == full ? most : 20;
      std::vector<Action> actions;
      if (before)
      {
         f.t.startBlock();
         f.blockAt((f.headTime() / 60'000'000 + 2) * 60'000'000);
         actions.push_back(priced_(f, Trade::service, 1'000'000, f.bob, market, b0, q0));
         if (first)
         {
            REQUIRE(show(false, f.t.pushTransaction(f.t.makeTransaction(std::move(actions)))) == "");
            actions.clear();
            f.t.startBlock();
         }
      }
      else if (!first)
         actions.push_back(ask_(f, Trade::service, 1'000'000, f.bob, market, false));
      if (!trade)
         actions.push_back(ask_(f, Trade::service, gas, f.alice, market, false));
      else
         actions.push_back(priced_(f, Trade::service, gas, f.alice, market, b0,
                                   into == high ? 30 : into == low ? 10 : q0));
      if (f.t.pushTransaction(f.t.makeTransaction(std::move(actions))).error)
         return false;
      f.t.startBlock();
      f.t.startBlock();
      const auto arg     = std::format("market: {}", market);
      const auto history = list<QHistory>(f, f.alice, "history", arg);
      const auto trades  = list<QTrade>(f, {}, "trades", arg);
      REQUIRE(history.size() <= 1);
      REQUIRE(trades.size() == (trade ? history.size() : 0) + before);
      // All of a request is kept or none of it: the candles are of the
      // trades that are kept
      for (u32 interval : intervals)
      {
         const auto candles = candlesOf(f, market, interval);
         REQUIRE(candles.size() == (trades.empty() ? 0 : 1));
         if (!candles.empty())
            REQUIRE(candles[0].trades == trades.size());
      }
      return history.size() == 1;
   };
   const auto least = [&](bool trade, bool first, Into into = fresh)
   {
      u64 no = 0, yes = 200'000;
      REQUIRE(indexed(yes, trade, first, into));
      while (yes - no > 1)
      {
         const u64 mid = no + (yes - no) / 2;
         (indexed(mid, trade, first, into) ? yes : no) = mid;
      }
      return yes;
   };
   const u64 plain = least(false, false), plainFirst = least(false, true);
   std::printf("index gas: an activity %llu (the first of a block %llu); stated %llu\n",
               static_cast<unsigned long long>(plain), static_cast<unsigned long long>(plainFirst),
               static_cast<unsigned long long>(Index::gas));
   u64 traded = 0, tradedFirst = 0;
   for (auto [into, name] : {std::pair{fresh, "new candles"}, std::pair{high, "a new high"},
                             std::pair{low, "a new low"}, std::pair{within, "neither"},
                             std::pair{full, "full volumes"}})
   {
      const u64 later = least(true, false, into), opening = least(true, true, into);
      std::printf("index gas: with a trade, %-12s %llu (the first of a block %llu)\n", name,
                  static_cast<unsigned long long>(later), static_cast<unsigned long long>(opening));
      traded      = std::max(traded, later);
      tradedFirst = std::max(tradedFirst, opening);
   }
   std::printf("index gas: with a trade, the most %llu (%llu); stated %llu\n",
               static_cast<unsigned long long>(traded), static_cast<unsigned long long>(tradedFirst),
               static_cast<unsigned long long>(Index::gasWithTrade));
   // What trade states is enough for the first of a block, and not much more
   CHECK(plainFirst <= Index::gas);
   CHECK(tradedFirst <= Index::gasWithTrade);
   CHECK(Index::gas <= plainFirst + plainFirst / 4);
   CHECK(Index::gasWithTrade <= tradedFirst + tradedFirst / 4);
}

TEST_CASE("bytes: the actions as they are packed", "[.bytes]")
{
   const auto hex = [](std::span<const char> bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       out;
      for (unsigned char b : bytes)
      {
         out += digits[b >> 4];
         out += digits[b & 15];
      }
      return out;
   };
   const AccountNumber a{"alice"};
   const transactor<Trade> t{a, Trade::service};
   const auto show_ = [&](const char* what, const Action& act)
   {
      std::printf("%-10s %s\n", what, hex(act.rawData).c_str());
   };
   show_("deposit", t.deposit(0x11223344, 0x0102030405060708));
   show_("withdraw", t.withdraw(0x11223344, 0x0102030405060708));
   show_("create", t.create(0x11223344, 0x55667788, 0x0102030405060708, 0x1112131415161718));
   show_("join", t.join(0x11223344, 0x0102030405060708));
   show_("leave", t.leave(0x11223344, 0x0102030405060708));
   show_("place", t.place(0x11223344, 1, 801, -3, 0x0102030405060708));
   show_("cancel", t.cancel(0x0102030405060708));
   show_("claim", t.claim(0x0102030405060708));
   show_("take", t.take(0x11223344, 1, 0x0102030405060708, Price{801, -3}, true));
   show_("take none", t.take(0x11223344, 1, 0x0102030405060708, std::nullopt, true));
   show_("take n f", t.take(0x11223344, 0, 0x0102030405060708, std::nullopt, false));
   std::printf("result u32  %s\n", hex(psio::to_pssz(std::uint32_t{0x11223344})).c_str());
   std::printf("result u64  %s\n", hex(psio::to_pssz(std::uint64_t{0x0102030405060708})).c_str());
   std::printf("result take %s\n", hex(psio::to_pssz(TakeResult{1, 2, 3, 4})).c_str());
   const transactor<Tokens> k{Trade::service, Tokens::service};
   std::printf("accept   %s\n", hex(psio::to_pssz(k.accept(0x11223344))).c_str());
   std::printf("pull     %s\n",
               hex(psio::to_pssz(k.transfer(
                       0x11223344, TokensAddress::held(a, Trade::service, Trade::setAside),
                       TokensAddress::own(Trade::service), Quantity{u64{0x0102030405060708}}, Memo{},
                       std::vector<std::uint8_t>{}, std::uint8_t{0}, std::uint8_t{0})))
                   .c_str());
   std::printf("pay      %s\n",
               hex(psio::to_pssz(k.transfer(0x11223344, TokensAddress::own(Trade::service),
                                            TokensAddress::own(a), Quantity{u64{0x0102030405060708}},
                                            Memo{}, std::vector<std::uint8_t>{}, std::uint8_t{0},
                                            std::uint8_t{0})))
                   .c_str());
   std::printf("alice %016llx trade %016llx tokens %016llx\n",
               static_cast<unsigned long long>(a.value),
               static_cast<unsigned long long>(Trade::service.value),
               static_cast<unsigned long long>(Tokens::service.value));
   for (const char* m : {"deposit", "withdraw", "create", "join", "leave", "place", "cancel", "claim",
                         "take", "accept", "transfer"})
      std::printf("method %-9s %016llx\n", m,
                  static_cast<unsigned long long>(MethodNumber{m}.value));
}

// ── the service's own entry point ─────────────────────────────────────────

TEST_CASE("chain: the calls to the token service are the SDK's", "[wire]")
{
   const AccountNumber      a{"alice"};
   const u64                self = Trade::service.value;
   const transactor<Tokens> sdk{Trade::service, Tokens::service};
   for (u32 token : {u32{1}, u32{0x11223344}, ~u32{0}})
   {
      char mine[TokenCall::acceptSize];
      TokenCall::acceptAction(mine, self, token);
      CHECK(std::vector<char>(mine, mine + sizeof(mine)) == psio::to_pssz(sdk.accept(token)));
      for (u64 amount : {u64{1}, u64{0x0102030405060708}, ~u64{0}})
      {
         // a deposit: from what the account set aside to the service's own
         char pull[TokenCall::transferSize];
         TokenCall::transferAction(pull, self, token, {a.value, self, Trade::setAside},
                                   {self, self, 0}, amount);
         CHECK(std::vector<char>(pull, pull + sizeof(pull)) ==
               psio::to_pssz(sdk.transfer(token, TokensAddress::held(a, Trade::service, Trade::setAside),
                                          TokensAddress::own(Trade::service), Quantity{amount},
                                          Memo{}, std::vector<std::uint8_t>{}, std::uint8_t{0},
                                          std::uint8_t{0})));
         // a withdrawal: from the service's own to the account's own
         char pay[TokenCall::transferSize];
         TokenCall::transferAction(pay, self, token, {self, self, 0}, {a.value, a.value, 0}, amount);
         CHECK(std::vector<char>(pay, pay + sizeof(pay)) ==
               psio::to_pssz(sdk.transfer(token, TokensAddress::own(Trade::service),
                                          TokensAddress::own(a), Quantity{amount}, Memo{},
                                          std::vector<std::uint8_t>{}, std::uint8_t{0},
                                          std::uint8_t{0})));
      }
   }
}

TEST_CASE("chain: what is not an action of trade is refused", "[chain][entry]")
{
   Fixture f;
   f.fund(f.alice, f.base, 2'000'000'000);
   f.fund(f.alice, f.quote, 200'000'000'000);
   REQUIRE(f.as(f.alice).create(f.base, f.quote, 1'000'000'000, 100'000'000'000).returnVal() == 1);
   (void)f.events();
   const auto push = [&](std::string_view method, std::vector<char> data)
   {
      const Action act{.sender  = f.alice,
                       .service = Trade::service,
                       .method  = MethodNumber{method},
                       .rawData = std::move(data)};
      const auto trace = f.t.pushTransaction(f.t.makeTransaction({act}));
      return trace.error.value_or("");
   };
   const transactor<Trade> t{f.alice, Trade::service};
   // The arguments as the encoder writes them are taken ...
   CHECK(push("take", t.take(1, buy, 1'000, std::nullopt, false).rawData) == "");
   CHECK(push("take", t.take(1, buy, 1'000, Price{1023, 0}, false).rawData) == "");
   CHECK(f.told().size() == 10);
   // ... and nothing else is
   const auto cut = [](std::vector<char> v)
   {
      v.pop_back();
      return v;
   };
   const auto more = [](std::vector<char> v)
   {
      v.push_back(0);
      return v;
   };
   const auto with = [](std::vector<char> v, std::size_t at, char byte)
   {
      v.at(at) = byte;
      return v;
   };
   const std::vector<std::pair<std::string_view, std::vector<char>>> actions{
       {"deposit", t.deposit(f.base, 1).rawData},
       {"withdraw", t.withdraw(f.base, 1).rawData},
       {"create", t.create(f.base, f.quote, 1'000'000, 1'000'000).rawData},
       {"join", t.join(1, 1).rawData},
       {"leave", t.leave(1, 1).rawData},
       {"place", t.place(1, ask, 900, -3, 10'000).rawData},
       {"cancel", t.cancel(1).rawData},
       {"claim", t.claim(1).rawData},
       {"take", t.take(1, buy, 1'000, std::nullopt, false).rawData},
       {"take", t.take(1, buy, 1'000, Price{1023, 0}, false).rawData}};
   for (const auto& [name, data] : actions)
   {
      INFO(name);
      const auto bad = "invalid argument encoding for " + std::string(name);
      CHECK(contains(push(name, {}), bad));
      CHECK(contains(push(name, cut(data)), bad));
      CHECK(contains(push(name, more(data)), bad));
      CHECK(contains(push(name, with(data, 0, static_cast<char>(data[0] + 1))), bad));
   }
   // `take`: the place of the limit, the limit's own size, and `rest`,
   // which is 0 or 1
   const auto bare  = t.take(1, buy, 1'000, std::nullopt, false).rawData;
   const auto limit = t.take(1, buy, 1'000, Price{1023, 0}, false).rawData;
   CHECK(contains(push("take", with(bare, 14, 14)), "invalid argument encoding for take"));
   CHECK(contains(push("take", with(bare, 15, 2)), "invalid argument encoding for take"));
   CHECK(contains(push("take", with(limit, 16, 2)), "invalid argument encoding for take"));
   CHECK(contains(push("burn", bare), "unknown service action"));
   CHECK(f.told().empty());
}

// ── what a query costs (not a test: run with "[qbench]") ──────────────────


namespace
{
   struct Bytes
   {
      std::string       contentType() const { return "application/octet-stream"; }
      std::vector<char> body() const { return bytes; }
      std::vector<char> bytes;
   };
   /// A pql client of the query service, as a page's plugin is one: the
   /// schema the service publishes, a text compiled against it, the answer
   /// read back as JSON
   struct Pql
   {
      using Schema = psio::graphql::pql::published_schema;
      using Query  = psio::graphql::pql::compiled_query;
      Fixture& f;
      Schema   schema;

      static const psio::pssz_ir::CustomHandlers& handlers()
      {
         static const auto all = psibase::psibase_types();
         return all;
      }
      static Schema fetch(Fixture& f)
      {
         auto reply = f.t.get(Trade::service, "/pql-schema");
         REQUIRE(reply.status == HttpStatus::ok);
         REQUIRE(reply.contentType == "application/octet-stream");
         auto schema = psio::graphql::pql::read_schema(reply.body);
         if (!schema.has_value())
            FAIL("the schema is not read: " + schema.error());
         return std::move(*schema);
      }
      explicit Pql(Fixture& f) : f(f), schema(fetch(f)) {}

      Query compile(std::string_view text) const
      {
         auto query = psio::graphql::pql::compile(schema, text, {.handlers = &handlers()});
         if (!query.has_value())
            FAIL(std::string(text) + ": " + query.error().message);
         return std::move(*query);
      }
      std::vector<char> post(std::optional<AccountNumber> a, const std::vector<char>& request) const
      {
         HttpReply reply;
         if (a)
         {
            if (!f.logins.count(*a))
               f.logins[*a] = f.t.login(*a, Trade::service);
            reply = f.t.post(Trade::service, "/pql", Bytes{request}, f.logins[*a]);
         }
         else
            reply = f.t.post(Trade::service, "/pql", Bytes{request});
         REQUIRE(reply.status == HttpStatus::ok);
         return std::move(reply.body);
      }
      std::string ask(std::optional<AccountNumber> a, std::string_view text) const
      {
         auto query   = compile(text);
         auto request = query.request();
         REQUIRE(request.has_value());
         auto json = psio::graphql::pql::read_answer(schema, query, post(a, *request), {.handlers = &handlers()});
         if (!json.has_value())
            FAIL(std::string(text) + ": the answer is not read: " + json.error());
         return *json;
      }
   };
}  // namespace

TEST_CASE("bench: what a query costs", "[.qbench]")
{
   Fixture    f;
   const auto alice = f.alice, bob = f.bob;
   for (auto a : {alice, bob})
   {
      f.fund(a, f.base, u64{1} << 57);
      f.fund(a, f.quote, u64{1} << 57);
   }
   // 110 markets; in the first a book of 110 asks and 110 bids, all
   // alice's, and 110 trades by bob
   for (u32 i = 0; i < 110; ++i)
      REQUIRE(f.as(alice).create(f.base, f.quote, 1'000'000'000, 100'000'000'000).succeeded());
   for (u32 i = 0; i < 110; ++i)
   {
      REQUIRE(f.as(alice).place(1, ask, static_cast<std::uint16_t>(820 + i), -3, 1'000'000).succeeded());
      REQUIRE(f.as(alice).place(1, bid, static_cast<std::uint16_t>(780 - i), -3, 100'000'000).succeeded());
      // (a minute apart: 110 candles of a minute)
      f.later(60);
      REQUIRE(f.as(bob).take(1, i % 2 ? buy : sell, 1'000, std::nullopt, false).succeeded());
   }
   f.t.startBlock();
   f.t.startBlock();
   const Pql  pql{f};
   const auto time = [&](const char* what, std::optional<AccountNumber> user, const std::string& text)
   {
      std::vector<long long> ns;
      std::size_t            bytes = 0;
      for (int i = 0; i < 40; ++i)
      {
         const auto t0   = std::chrono::steady_clock::now();
         const auto body = user ? f.queryAs(*user, text) : f.query(text);
         const auto t1   = std::chrono::steady_clock::now();
         ns.push_back(std::chrono::duration_cast<std::chrono::nanoseconds>(t1 - t0).count());
         bytes = body.size();
         REQUIRE(!contains(body, "errors"));
      }
      // The same by pql; the request is compiled once, as a page does it
      const auto             request = pql.compile(text).request();
      std::vector<long long> binary;
      std::size_t            binaryBytes = 0;
      REQUIRE(request.has_value());
      for (int i = 0; i < 40; ++i)
      {
         const auto t0   = std::chrono::steady_clock::now();
         const auto body = pql.post(user, *request);
         const auto t1   = std::chrono::steady_clock::now();
         binary.push_back(std::chrono::duration_cast<std::chrono::nanoseconds>(t1 - t0).count());
         binaryBytes = body.size();
      }
      std::printf("qbench %-22s text %7lld ns (99%%: %7lld) %6zu bytes | pql %7lld ns (99%%: %7lld) %6zu bytes, "
                  "asked in %zu\n",
                  what, Times::at(ns, 50), Times::at(ns, 99), bytes, Times::at(binary, 50), Times::at(binary, 99),
                  binaryBytes, request->size());
   };
   const auto pub = [](const std::string& inner) { return "{ public { " + inner + " } }"; };
   const auto me  = [](const std::string& inner) { return "{ me(user: \"alice\") { " + inner + " } }"; };
   const auto conn = [](const char* fields)
   { return std::format(" {{ edges {{ node {{ {} }} cursor }} pageInfo {{ hasNextPage }} }}", fields); };
   time("market(id)", {}, pub(std::format("market(id: 1) {{ {} }}", QMarket::fields)));
   for (int n : {10, 100})
   {
      const auto tag = [&](const char* q) { return std::format("{} first {}", q, n); };
      time(tag("markets").c_str(), {}, pub(std::format("markets(first: {})", n) + conn(QMarket::fields)));
      time(tag("levels").c_str(), {},
           pub(std::format("levels(market: 1, side: 1, first: {})", n) + conn(QLevel::fields)));
      time(tag("trades").c_str(), {},
           pub(std::format("trades(market: 1, first: {})", n) + conn(QTrade::fields)));
      time(tag("candles").c_str(), {},
           pub(std::format("candles(market: 1, interval: 60, first: {})", n) + conn(QCandle::fields)));
      time(tag("balances").c_str(), alice, me(std::format("balances(first: {})", n) + conn(QBalance::fields)));
      time(tag("orders").c_str(), alice,
           me(std::format("orders(market: 1, first: {})", n) + conn(QOrder::fields)));
      time(tag("poolShares").c_str(), alice, me(std::format("poolShares(first: {})", n) + conn(QShare::fields)));
      time(tag("history").c_str(), alice,
           me(std::format("history(market: 1, first: {})", n) + conn(QHistory::fields)));
   }
}

// The tester does a block's index work when the block is finished. Blocks of
// the same number of transactions are finished with one request in each and
// with 21: the difference is what twenty requests cost the index thread.
TEST_CASE("bench: what the index thread spends on a request", "[.ibench]")
{
   if (!present(probe))
   {
      WARN(probe << " is not here: not run");
      return;
   }
   Fixture    f{false, probe};
   u32        market = 5000;
   const int  txs    = 20;
   // `same`: every request is of one market (and of an account of its
   // own), so all but the first trade of a minute find their four candles;
   // otherwise each is of a market of its own and makes four
   u64        who    = 1'000'000;
   const auto finish = [&](int each, bool trade, bool same = false)
   {
      std::vector<long long> ns;
      for (int rep = 0; rep < 40; ++rep)
      {
         for (int i = 0; i < txs; ++i)
         {
            std::vector<Action> actions;
            for (int j = 0; j < each; ++j)
               actions.push_back(ask_(f, Trade::service, trade ? Index::gasWithTrade : Index::gas,
                                      same ? AccountNumber{++who} : f.alice, same ? 4'999 : ++market, trade));
            REQUIRE(!f.t.pushTransaction(f.t.makeTransaction(std::move(actions))).error);
         }
         const auto t0 = std::chrono::steady_clock::now();
         f.t.finishBlock();
         const auto t1 = std::chrono::steady_clock::now();
         ns.push_back(std::chrono::duration_cast<std::chrono::nanoseconds>(t1 - t0).count());
      }
      return Times::at(ns, 50);
   };
   // On the chain's thread: the same action with the request and without
   {
      Times nothing, plain, traded;
      for (int i = 0; i < 300; ++i)
      {
         ++market;
         nothing.add(f.t.pushTransaction(f.t.makeTransaction(
             {transactor<TradeProbe>{f.alice, Trade::service}.idle(Index::gas, f.alice.value, market, false)})));
         plain.add(f.t.pushTransaction(
             f.t.makeTransaction({ask_(f, Trade::service, Index::gas, f.alice, market, false)})));
         traded.add(f.t.pushTransaction(
             f.t.makeTransaction({ask_(f, Trade::service, Index::gasWithTrade, f.alice, market, true)})));
      }
      std::printf("ibench on the chain's thread: an action that does nothing %lld ns, one that makes a request "
                  "%lld ns, one with a trade %lld ns (99%%: %lld, %lld, %lld)\n",
                  Times::at(nothing.mine, 50), Times::at(plain.mine, 50), Times::at(traded.mine, 50),
                  Times::at(nothing.mine, 99), Times::at(plain.mine, 99), Times::at(traded.mine, 99));
      f.t.finishBlock();
   }
   for (int round = 0; round < 3; ++round)
   {
      const long long one = finish(1, false), many = finish(21, false);
      const long long oneT = finish(1, true), manyT = finish(21, true);
      const long long oneS = finish(1, true, true), manyS = finish(21, true, true);
      std::printf("ibench finishing a block of %d transactions: 1 request each %lld ns, 21 each %lld ns: %lld ns a "
                  "request; with a trade %lld and %lld: %lld ns a request; with a trade into candles that are there "
                  "%lld and %lld: %lld ns a request\n",
                  txs, one, many, (many - one) / (20 * txs), oneT, manyT, (manyT - oneT) / (20 * txs), oneS, manyS,
                  (manyS - oneS) / (20 * txs));
   }
   // every one of them was kept
   f.t.startBlock();
   f.t.startBlock();
   CHECK(list<QHistory>(f, f.alice, "history", std::format("market: {}", market)).size() == 1);
   CHECK(list<QTrade>(f, {}, "trades", std::format("market: {}", market)).size() == 1);
}

// The page asks by pql where the service publishes a schema. Every query,
// asked both ways of the same chain, says the same.
TEST_CASE("chain: every query answers by pql what it answers as text", "[chain][pql]")
{
   Fixture f;
   replay(f);
   f.t.startBlock();
   f.t.startBlock();
   const Pql  pql{f};
   const auto conn = [](const char* fields)
   {
      return std::format(" {{ edges {{ node {{ {} }} cursor }} pageInfo {{ hasNextPage endCursor }} }}", fields);
   };
   // A number and a decimal string of the same value are the same answer
   // (the text form writes a 128-bit number bare, a pql client reads it to
   // a string): a string of digits loses its quotes on both sides
   const auto byValue = [](std::string_view json)
   {
      std::string out;
      for (std::size_t i = 0; i < json.size();)
      {
         if (json[i] == '"')
         {
            std::size_t j = i + 1;
            while (j < json.size() && json[j] >= '0' && json[j] <= '9')
               ++j;
            if (j > i + 1 && j < json.size() && json[j] == '"')
            {
               out.append(json.substr(i + 1, j - i - 1));
               i = j + 1;
               continue;
            }
         }
         out.push_back(json[i++]);
      }
      return out;
   };
   unsigned   rows = 0, wide = 0;
   const auto same = [&](std::optional<AccountNumber> user, const std::string& inner)
   {
      const std::string text =
          user ? std::format("{{ me(user: \"{}\") {{ {} }} }}", user->str(), inner) : "{ public { " + inner + " } }";
      const auto a = user ? f.queryAs(*user, text) : f.query(text);
      const auto b = pql.ask(user, text);
      INFO(text);
      INFO(a);
      INFO(b);
      CHECK(byValue(a) == byValue(b));
      wide += a != b;
      CHECK(!contains(a, "errors"));
      for (std::size_t at = a.find("\"cursor\""); at != std::string::npos; at = a.find("\"cursor\"", at + 1))
         ++rows;
   };
   same({}, std::format("market(id: 1) {{ {} }}", QMarket::fields));
   same({}, std::format("market(id: 77) {{ {} }}", QMarket::fields));
   for (const char* page : {"first: 100", "first: 2", "first: 0"})
   {
      same({}, std::format("markets({})", page) + conn(QMarket::fields));
      for (u32 market : {1u, 2u})
      {
         same({}, std::format("levels(market: {}, side: 0, {})", market, page) + conn(QLevel::fields));
         same({}, std::format("levels(market: {}, side: 1, {})", market, page) + conn(QLevel::fields));
         same({}, std::format("trades(market: {}, {})", market, page) + conn(QTrade::fields));
         for (u32 interval : intervals)
            same({}, std::format("candles(market: {}, interval: {}, {})", market, interval, page) +
                         conn(QCandle::fields));
      }
      for (auto user : {f.alice, f.bob, f.carol})
      {
         same(user, std::format("balances({})", page) + conn(QBalance::fields));
         same(user, std::format("poolShares({})", page) + conn(QShare::fields));
         for (u32 market : {0u, 1u, 2u})
         {
            same(user, std::format("orders(market: {}, {})", market, page) + conn(QOrder::fields));
            same(user, std::format("history(market: {}, {})", market, page) + conn(QHistory::fields));
         }
      }
   }
   std::printf("pql: %u rows read both ways; %u answers differ in how a number is written\n", rows, wide);
   CHECK(rows >= 50);
   // What is no interval is refused in the same words both ways
   {
      const std::string bad =
          "{ public { candles(market: 1, interval: 61, first: 5)" + conn(QCandle::fields) + " } }";
      const auto        a = f.query(bad), b = pql.ask({}, bad);
      INFO(a);
      INFO(b);
      CHECK(contains(a, "bad interval"));
      CHECK(contains(b, "bad interval"));
      CHECK(!contains(b, "\"start\""));
   }
   // Another account's, and nobody's: refused both ways
   const std::string hers = std::format("{{ me(user: \"alice\") {{ balances(first: 5){} }} }}", conn(QBalance::fields));
   for (std::optional<AccountNumber> who : {std::optional<AccountNumber>{f.bob}, std::optional<AccountNumber>{}})
   {
      const auto a = who ? f.queryAs(*who, hers) : f.query(hers);
      const auto b = pql.ask(who, hers);
      INFO(a);
      INFO(b);
      CHECK(contains(a, "permission denied"));
      CHECK(contains(b, "permission denied"));
      CHECK(!contains(b, "\"amount\""));
   }
}
