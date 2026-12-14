// The driver of to-noah/0157 section 7 (noah): ONE test program for both builds of `trade`. It knows the standard's wire
// (Amendments 2, 3, 5, 6) and nothing of either build: it installs the wasm files it is given by path, plays a flat scenario
// file (trade/flatten.py), and prints what happened as lines "TD ..." for trade/compare.py.
//
//   TRADE_WASM, TRADE_QUERY_WASM [, TRADE_QUERY_FLAGS, TRADE_INDEX_WASM, TRADE_INDEX_FLAGS]   the build
//   TRADE_SCENARIO   flat scenario file      TRADE_EVERY   state after every Nth action (default 1; 0: only at the end)
//   TRADE_QUERIES    0: no queries (actions, events and token figures only)
//
//   psitest TradeDriver-test.wasm "[conform]"
//   psitest TradeDriver-test.wasm "[bench]"      the measured stream of trade/bench.py (lines "label" and "bench" in it):
//       TD T <label> <action> <us of pushTransaction> <ns inside the actions> <ok|ERR text> <finishtx arguments, hex, or ->
//       TD F <label> <transactions in the block> <of them ok> <us of finishBlock> <events of trade in the block>
//       TD G text|pql <query> <first> <us of the request> <answer bytes> <status> [<us compile> <us read> <JSON bytes>]
#include <catch2/catch_all.hpp>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <map>
#include <sstream>
#include <string>
#include <vector>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/UiEvent.hpp>
#include <psibase/fileUtil.hpp>
#include <psibase/schema.hpp>
#include <psio/graphql/pql_client.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/HttpServer.hpp>
#include <services/system/SetCode.hpp>
#include <services/user/Tokens.hpp>

using namespace SystemService;
using namespace UserService;
using namespace psibase;

namespace
{
   using u128 = unsigned __int128;

   // ---- the standard's wire (W1, E1, E2) -------------------------------------------------------------------------
   struct Price
   {
      std::uint16_t m = 0;
      std::int8_t   x = 0;
   };
   PSIO_REFLECT(Price, m, x)
   struct TakeResult
   {
      std::uint64_t base = 0, quote = 0, fee = 0, order = 0;
   };
   PSIO_REFLECT(TakeResult, base, quote, fee, order)

   struct Traded
   {
      std::uint32_t market = 0;
      std::uint8_t  side   = 0;
      std::uint64_t base = 0, quote = 0, fee = 0, poolBase = 0;
      std::uint32_t legs = 0;
   };
   PSIO_REFLECT(Traded, market, side, base, quote, fee, poolBase, legs)
   struct Activity
   {
      AccountNumber account;
      std::uint32_t market = 0;
      std::uint8_t  kind   = 0;
      std::uint32_t token  = 0;
      std::uint64_t amount = 0, base = 0, quote = 0, fee = 0, order = 0;
   };
   PSIO_REFLECT(Activity, account, market, kind, token, amount, base, quote, fee, order)
   struct MarketCreated
   {
      std::uint32_t market = 0, base = 0, quote = 0;
   };
   PSIO_REFLECT(MarketCreated, market, base, quote)
   struct PoolChanged
   {
      std::uint32_t market = 0;
      std::uint64_t poolBase = 0, poolQuote = 0, shares = 0, feeBase = 0, feeQuote = 0;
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
      AccountNumber account;
      std::uint32_t token  = 0;
      std::uint64_t amount = 0;
   };
   PSIO_REFLECT(BalanceChanged, account, token, amount)
   struct OrderChanged
   {
      AccountNumber account;
      std::uint64_t order      = 0;
      std::uint32_t market     = 0;
      std::uint8_t  side       = 0;
      std::uint16_t m          = 0;
      std::int8_t   x          = 0;
      std::uint32_t generation = 0;
      u128          shares     = 0;
      u128          acc0       = 0;
      std::uint64_t taken      = 0;
      bool          open       = false;
   };
   PSIO_REFLECT(OrderChanged, account, order, market, side, m, x, generation, shares, acc0, taken, open)
   struct PoolShareChanged
   {
      AccountNumber account;
      std::uint32_t market = 0;
      std::uint64_t shares = 0;
   };
   PSIO_REFLECT(PoolShareChanged, account, market, shares)

   const AccountNumber trade{"trade"};
   const AccountNumber rtrade{"trade+1"};
   const AccountNumber itrade{"trade+2"};

   std::string env(const char* name, const char* fallback = "")
   {
      const char* v = std::getenv(name);
      return v ? v : fallback;
   }

   std::string dec(u128 v)
   {
      if (v == 0)
         return "0";
      std::string s;
      while (v)
      {
         s.insert(s.begin(), char('0' + int(v % 10)));
         v /= 10;
      }
      return s;
   }

   std::string esc(std::string_view s)
   {
      std::string out;
      for (char c : s)
      {
         if (c == '"' || c == '\\')
         {
            out += '\\';
            out += c;
         }
         else if (c == '\n')
            out += "\\n";
         else if (static_cast<unsigned char>(c) < 0x20)
            out += ' ';
         else
            out += c;
      }
      return out;
   }

   std::string hex(const std::vector<char>& v)
   {
      static const char* d = "0123456789abcdef";
      std::string        s;
      for (unsigned char c : v)
      {
         s += d[c >> 4];
         s += d[c & 15];
      }
      return s;
   }

   // One event of `trade` as JSON, by E1's number and E2's record
   std::string eventJson(unsigned bit, const std::vector<char>& data)
   {
      std::ostringstream o;
      auto               n = [](auto v) { return std::to_string(static_cast<unsigned long long>(v)); };
      try
      {
         switch (bit)
         {
            case 0:
            {
               auto e = psio::from_pssz<Traded>(data);
               o << "{\"event\":\"traded\",\"market\":" << e.market << ",\"side\":" << int(e.side) << ",\"base\":" << e.base
                 << ",\"quote\":" << e.quote << ",\"fee\":" << e.fee << ",\"poolBase\":" << e.poolBase << ",\"legs\":" << e.legs << "}";
               break;
            }
            case 1:
            {
               auto e = psio::from_pssz<Activity>(data);
               o << "{\"event\":\"activity\",\"account\":\"" << e.account.str() << "\",\"market\":" << e.market << ",\"kind\":" << int(e.kind)
                 << ",\"token\":" << e.token << ",\"amount\":" << e.amount << ",\"base\":" << e.base << ",\"quote\":" << e.quote
                 << ",\"fee\":" << e.fee << ",\"order\":" << e.order << "}";
               break;
            }
            case 2:
            {
               auto e = psio::from_pssz<MarketCreated>(data);
               o << "{\"event\":\"marketCreated\",\"market\":" << e.market << ",\"base\":" << e.base << ",\"quote\":" << e.quote << "}";
               break;
            }
            case 3:
            {
               auto e = psio::from_pssz<PoolChanged>(data);
               o << "{\"event\":\"poolChanged\",\"market\":" << e.market << ",\"poolBase\":" << e.poolBase << ",\"poolQuote\":" << e.poolQuote
                 << ",\"shares\":" << e.shares << ",\"feeBase\":" << e.feeBase << ",\"feeQuote\":" << e.feeQuote << "}";
               break;
            }
            case 4:
            {
               auto e = psio::from_pssz<LevelChanged>(data);
               o << "{\"event\":\"levelChanged\",\"market\":" << e.market << ",\"side\":" << int(e.side) << ",\"m\":" << e.m << ",\"x\":" << int(e.x)
                 << ",\"generation\":" << e.generation << ",\"remaining\":" << e.remaining << ",\"shares\":\"" << dec(e.shares)
                 << "\",\"acc\":\"" << dec(e.acc) << "\",\"open\":" << (e.open ? "true" : "false") << "}";
               break;
            }
            case 5:
            {
               auto e = psio::from_pssz<BalanceChanged>(data);
               o << "{\"event\":\"balanceChanged\",\"account\":\"" << e.account.str() << "\",\"token\":" << e.token << ",\"amount\":" << e.amount << "}";
               break;
            }
            case 6:
            {
               auto e = psio::from_pssz<OrderChanged>(data);
               o << "{\"event\":\"orderChanged\",\"account\":\"" << e.account.str() << "\",\"order\":" << e.order << ",\"market\":" << e.market
                 << ",\"side\":" << int(e.side) << ",\"m\":" << e.m << ",\"x\":" << int(e.x) << ",\"generation\":" << e.generation
                 << ",\"shares\":\"" << dec(e.shares) << "\",\"acc0\":\"" << dec(e.acc0) << "\",\"taken\":" << e.taken
                 << ",\"open\":" << (e.open ? "true" : "false") << "}";
               break;
            }
            case 7:
            {
               auto e = psio::from_pssz<PoolShareChanged>(data);
               o << "{\"event\":\"poolShareChanged\",\"account\":\"" << e.account.str() << "\",\"market\":" << e.market << ",\"shares\":" << e.shares << "}";
               break;
            }
            default:
               o << "{\"event\":\"UNKNOWN\",\"bit\":" << bit << ",\"data\":\"" << hex(data) << "\"}";
         }
      }
      catch (std::exception& e)
      {
         o.str("");
         o << "{\"event\":\"UNDECODED\",\"bit\":" << bit << ",\"data\":\"" << hex(data) << "\",\"why\":\"" << esc(e.what()) << "\"}";
      }
      return o.str();
   }

   struct Line
   {
      std::string              sender, action;
      std::vector<long long>   a;
      std::vector<std::string> raw;
   };

   std::vector<Line> readScenario(const std::string& path)
   {
      std::ifstream in(path);
      REQUIRE(in.good());
      std::vector<Line> out;
      std::string       text;
      while (std::getline(in, text))
      {
         std::istringstream s(text);
         Line               l;
         s >> l.sender >> l.action;
         std::string w;
         while (s >> w)
         {
            l.raw.push_back(w);
            l.a.push_back(std::strtoll(w.c_str(), nullptr, 10));
         }
         if (!l.sender.empty())
            out.push_back(std::move(l));
      }
      return out;
   }

   struct Driver
   {
      DefaultTestChain           t;
      std::vector<AccountNumber> accounts;
      std::vector<std::uint32_t> tokens;
      std::uint32_t              markets = 0;  // as the driver saw them created
      bool                       queries = true;
      bool                       candles = false;  // TRADE_CANDLES=1: Amendment 11's query is asked too
      bool                       pages   = false;  // TRADE_A15=1: Amendment 15's `page` is asked of every order
      std::map<AccountNumber, std::string> logins;

      void install()
      {
         auto wasm  = env("TRADE_WASM");
         auto query = env("TRADE_QUERY_WASM");
         auto index = env("TRADE_INDEX_WASM");
         REQUIRE(!wasm.empty());
         t.addService(trade, wasm.c_str());
         auto sub = [&](AccountNumber acc, const std::string& file, std::uint64_t flags)
         {
            auto made = t.pushTransaction(t.makeTransaction(
                {transactor<Accounts>{trade, Accounts::service}.newAccount(acc, AuthAny::service, NewAccountMode::requireNew)}));
            REQUIRE(show(false, made) == "");
            std::vector<Action> acts{transactor<SetCode>{acc, SetCode::service}.setCode(acc, 0, 0, readWholeFile(file))};
            if (flags)
               acts.push_back(transactor<SetCode>{SetCode::service, SetCode::service}.setFlags(acc, flags));
            auto set = t.pushTransaction(t.makeTransaction(std::move(acts)));
            REQUIRE(show(false, set) == "");
         };
         if (!query.empty())
         {
            // L2 (measuring arrangement only): TRADE_QUERY_FLAGS = the privileged code flag, so that the query service can
            // open an index thread's database itself; 0 once `db` has the read rule (L1)
            sub(rtrade, query, std::strtoull(env("TRADE_QUERY_FLAGS", "0").c_str(), nullptr, 0));
            auto reg = t.pushTransaction(t.makeTransaction(
                {transactor<HttpServer>{trade, HttpServer::service}.registerServer(rtrade)}));
            REQUIRE(show(false, reg) == "");
         }
         // L1: the `db` service with the read rule for index threads' databases, when one is given
         auto db = env("TRADE_DB_WASM");
         if (!db.empty())
         {
            AccountNumber dbAcc{"db"};
            auto set = t.pushTransaction(t.makeTransaction(
                {transactor<SetCode>{dbAcc, SetCode::service}.setCode(dbAcc, 0, 0, readWholeFile(db))}));
            REQUIRE(show(false, set) == "");
            std::printf("TD db replaced by %s\n", db.c_str());
         }
         if (!index.empty())
            sub(itrade, index, std::strtoull(env("TRADE_INDEX_FLAGS", "0").c_str(), nullptr, 0));
         t.finishBlock();
         t.startBlock();
         std::printf("TD install trade=%s query=%s index=%s\n", wasm.c_str(), query.c_str(), index.c_str());
      }

      void fund(const Line& setup)
      {
         auto issuer = t.from(t.addAccount("issuer"_a));
         auto mint   = static_cast<std::uint64_t>(setup.a[0]);
         auto ntok   = static_cast<std::size_t>(setup.a[1]);
         for (std::size_t i = 2; i < setup.raw.size(); ++i)
            accounts.push_back(t.addAccount(AccountNumber{setup.raw[i]}));
         for (std::size_t k = 0; k < ntok; ++k)
         {
            auto id = issuer.to<Tokens>().create(Precision{0}, Quantity{mint * accounts.size()}).returnVal();
            tokens.push_back(id);
            REQUIRE(issuer.to<Tokens>().mint(id, Quantity{mint * accounts.size()}, psibase::Memo{"supply"}).succeeded());
            for (auto a : accounts)
            {
               // T9: every test account accepts deposits of the test tokens
               REQUIRE(t.from(a).to<Tokens>().accept(id).succeeded());
               REQUIRE(t.from(a).to<Tokens>().setState(id, std::uint8_t{1}).succeeded());
               REQUIRE(issuer.to<Tokens>()
                           .transfer(id, TokensAddress::own(issuer.id), TokensAddress::own(a), Quantity{mint}, psibase::Memo{""},
                                     std::vector<std::uint8_t>{}, std::uint8_t{0}, std::uint8_t{0})
                           .succeeded());
            }
            std::printf("TD token %zu id %u\n", k + 1, id);
         }
      }

      // The scenario's token numbers are 1..n; the chain's ids are what create returned
      std::uint32_t tok(long long n) const
      {
         return n >= 1 && static_cast<std::size_t>(n) <= tokens.size() ? tokens[n - 1] : static_cast<std::uint32_t>(n);
      }

      Action action(const Line& l) const
      {
         AccountNumber     sender{l.sender};
         const auto&       a = l.a;
         std::vector<char> data;
         std::string       method = l.action;
         AccountNumber     service = trade;
         if (l.action == "credit")
         {
            // T2: the depositor sets the amount aside for trade
            service = Tokens::service;
            method  = "transfer";
            data    = psio::to_pssz(std::tuple(tok(a[0]), TokensAddress::own(sender), TokensAddress::held(sender, trade, 16),
                                               Quantity{static_cast<std::uint64_t>(a[1])}, psibase::Memo{""},
                                               std::vector<std::uint8_t>{}, std::uint8_t{0}, std::uint8_t{0}));
         }
         else if (l.action == "deposit" || l.action == "withdraw")
            data = psio::to_pssz(std::tuple(tok(a[0]), std::uint64_t(a[1])));
         else if (l.action == "create")
            data = psio::to_pssz(std::tuple(tok(a[0]), tok(a[1]), std::uint64_t(a[2]), std::uint64_t(a[3])));
         else if (l.action == "join" || l.action == "leave")
            data = psio::to_pssz(std::tuple(std::uint32_t(a[0]), std::uint64_t(a[1])));
         else if (l.action == "place")
            data = psio::to_pssz(std::tuple(std::uint32_t(a[0]), std::uint8_t(a[1]), std::uint16_t(a[2]), std::int8_t(a[3]), std::uint64_t(a[4])));
         else if (l.action == "cancel" || l.action == "claim")
            data = psio::to_pssz(std::tuple(std::uint64_t(a[0])));
         else if (l.action == "cancelAll")  // Amendment 15, P6
            data = psio::to_pssz(std::tuple(std::uint32_t(a[0])));
         else if (l.action == "take")
         {
            std::optional<Price> limit;
            if (a[3])
               limit = Price{std::uint16_t(a[4]), std::int8_t(a[5])};
            data = psio::to_pssz(std::tuple(std::uint32_t(a[0]), std::uint8_t(a[1]), std::uint64_t(a[2]), limit, a[6] != 0));
         }
         else
            FAIL("unknown action " + l.action);
         return Action{.sender = sender, .service = service, .method = MethodNumber{method}, .rawData = std::move(data)};
      }

      static std::vector<char> retval(const TransactionTrace& trace)
      {
         if (trace.actionTraces.empty())
            return {};
         auto all = psio::from_pssz<std::vector<std::vector<char>>>(trace.actionTraces.back().rawRetval);
         return all.empty() ? std::vector<char>{} : all[0];
      }

      std::string gql(AccountNumber host, const std::string& text, const std::optional<std::string>& token)
      {
         std::optional<std::string_view> tk;
         if (token)
            tk = *token;
         auto reply = t.post(host, "/graphql", GraphQLBody{text}, tk);
         return std::string(reply.body.begin(), reply.body.end());
      }

      // A whole connection, page by page (first: 100): prints each page's answer
      void list(const char* label, const std::string& root, const std::string& field, const std::string& args,
                const std::string& node, const std::optional<std::string>& token, std::size_t n)
      {
         std::string after;
         for (int page = 0; page < 200; ++page)
         {
            std::string q = "{ " + root + " { " + field + "(" + args + (args.empty() ? "" : ", ") + "first: 100" +
                            (after.empty() ? "" : ", after: \"" + after + "\"") + ") { edges { node { " + node +
                            " } } pageInfo { hasNextPage endCursor } } } }";
            auto a = gql(trade, q, token);
            std::printf("TD Q %zu %s %d %s\n", n, label, page, a.c_str());
            if (a.find("\"hasNextPage\":true") == std::string::npos)
               break;
            auto p = a.find("\"endCursor\":\"");
            if (p == std::string::npos)
               break;
            p += 13;
            after = a.substr(p, a.find('"', p) - p);
         }
      }

      void state(std::size_t n)
      {
         // I4: an index thread's tables are read a block late
         t.finishBlock();
         t.startBlock();
         t.finishBlock();
         t.startBlock();
         if (queries)
         {
            list("markets", "public", "markets", "",
                 std::string("id base quote poolBase poolQuote shares feeBase feeQuote") + (pages ? " bestBid { m x } bestAsk { m x }" : ""),
                 std::nullopt, n);
            for (std::uint32_t mk = 1; mk <= markets; ++mk)
            {
               auto m = std::to_string(mk);
               for (int side = 0; side < 2; ++side)
                  list(("levels/" + m + "/" + std::to_string(side)).c_str(), "public", "levels",
                       "market: " + m + ", side: " + std::to_string(side), "m x generation remaining shares acc", std::nullopt, n);
               list(("trades/" + m).c_str(), "public", "trades", "market: " + m,
                    std::string("market side base quote fee poolBase legs") + (candles ? " time" : ""), std::nullopt, n);
               if (candles)
                  for (int interval : {5, 15, 60, 300, 3600, 86400})
                     list(("candles/" + m + "/" + std::to_string(interval)).c_str(), "public", "candles",
                          "market: " + m + ", interval: " + std::to_string(interval),
                          "start openQuote openBase highQuote highBase lowQuote lowBase closeQuote closeBase volumeBase volumeQuote trades",
                          std::nullopt, n);
            }
            if (candles)
            {
               // Note 1 to Amendment 11: another interval is the query error "bad interval"; no such market is an empty page
               list("candlesBadInterval", "public", "candles", "market: 1, interval: 61", "start trades", std::nullopt, n);
               list("candlesNoMarket", "public", "candles", "market: 9999, interval: 60", "start trades", std::nullopt, n);
            }
            for (auto a : accounts)
            {
               // one login per account for the whole run (a second login of the same account is refused "Login already used")
               if (!logins.count(a))
                  logins[a] = t.login(a, trade);
               std::optional<std::string> token = logins[a];
               auto root  = "me(user: \"" + a.str() + "\")";
               list(("balances/" + a.str()).c_str(), root, "balances", "", "token amount", token, n);
               list(("poolShares/" + a.str()).c_str(), root, "poolShares", "", "market shares", token, n);
               if (pages)  // Amendment 16, R3
                  list(("activity/" + a.str()).c_str(), root, "activity", "", "account market kind token amount base quote fee order", token, n);
               for (std::uint32_t mk = 0; mk <= markets; ++mk)
               {
                  auto m = std::to_string(mk);
                  if (mk || pages)  // Amendment 16, R1: market 0 is every market, by page then id
                     list(("orders/" + a.str() + "/" + m).c_str(), root, "orders", "market: " + m,
                          std::string("id market side m x generation shares acc0 taken remaining claimable open") + (pages ? " page" : ""), token, n);
                  list(("history/" + a.str() + "/" + m).c_str(), root, "history", "market: " + m,
                       std::string("account market kind token amount base quote fee order") + (candles ? " time" : ""), token, n);
               }
            }
         }
         // T8: what the token service holds
         for (std::size_t k = 0; k < tokens.size(); ++k)
         {
            auto id = tokens[k];
            auto h  = t.from(trade).to<Tokens>().getBalance(id, trade).returnVal();
            std::printf("TD H %zu token %zu holding %llu\n", n, k + 1, static_cast<unsigned long long>(h.value));
            for (auto a : accounts)
            {
               auto own   = t.from(a).to<Tokens>().getBalance(id, a).returnVal();
               auto aside = t.from(a).to<Tokens>().getEscrow(id, TokensAddress::held(a, trade, 16)).returnVal();
               std::printf("TD B %zu %s token %zu own %llu aside %llu\n", n, a.str().c_str(), k + 1,
                           static_cast<unsigned long long>(own.value), static_cast<unsigned long long>(aside.amount.value));
            }
         }
      }

      struct PqlBody
      {
         std::string       contentType() const { return "application/x-pql"; }
         std::vector<char> body() const { return bytes; }
         std::vector<char> bytes;
      };

      static void finishTx(const ActionTrace& a, std::string& out)
      {
         if (a.action.method == MethodNumber{"finishtx"})
            out = hex(a.action.rawData);
         for (const auto& i : a.innerTraces)
            if (auto* x = std::get_if<ActionTrace>(&i.inner))
               finishTx(*x, out);
      }

      // Time by service inside one action trace: each trace's own time (its total less its inner actions') goes to its service
      static void split(const ActionTrace& a, std::map<std::string, long long>& out)
      {
         long long own = a.totalTime.count();
         for (const auto& i : a.innerTraces)
            if (auto* x = std::get_if<ActionTrace>(&i.inner))
            {
               own -= x->totalTime.count();
               split(*x, out);
            }
         out[a.action.service.str()] += own;
         out["#calls:" + a.action.service.str()] += 1;
      }

      void benchQueries(std::size_t reps)
      {
         using clock = std::chrono::steady_clock;
         auto us = [](clock::time_point a) { return (long long)std::chrono::duration_cast<std::chrono::microseconds>(clock::now() - a).count(); };
         t.finishBlock();
         t.startBlock();
         t.finishBlock();
         t.startBlock();
         AccountNumber who{"makera"};
         if (!logins.count(who))
            logins[who] = t.login(who, trade);
         std::string token = logins[who];
         bool        answers = env("TRADE_BENCH_ANSWERS", "0") != "0";
         struct Q
         {
            std::string name, root, field, args, node;
         };
         std::string    me = "me(user: \"makera\")";
         std::vector<Q> qs{
             {"markets", "public", "markets", "", "id base quote poolBase poolQuote shares feeBase feeQuote"},
             {"levels-bid", "public", "levels", "market: 1, side: 0", "m x generation remaining shares acc"},
             {"levels-ask", "public", "levels", "market: 1, side: 1", "m x generation remaining shares acc"},
             {"trades", "public", "trades", "market: 1", "market side base quote fee poolBase legs"},
             {"balances", me, "balances", "", "token amount"},
             {"poolShares", me, "poolShares", "", "market shares"},
             {"orders", me, "orders", "market: 1", "id market side m x generation shares acc0 taken remaining claimable open"},
             {"history", me, "history", "market: 1", "account market kind token amount base quote fee order"},
         };
         // the schema the query service publishes, once
         auto start  = clock::now();
         auto sreply = t.http<HttpReply>(HttpRequestBuilder{}.auth_bearer(token).get(trade, "/pql-schema"));
         std::printf("TD G schema status %d bytes %zu us %lld\n", int(sreply.status), sreply.body.size(), us(start));
         auto       schema   = psio::graphql::pql::read_schema(sreply.body);
         const auto handlers = psibase::psibase_types();
         if (!schema)
            std::printf("TD G schema UNREADABLE %s\n", esc(schema.error()).c_str());
         for (const auto& q : qs)
            for (int first : {10, 100})
            {
               std::string text = "{ " + q.root + " { " + q.field + "(" + q.args + (q.args.empty() ? "" : ", ") +
                                  "first: " + std::to_string(first) +
                                  ") { edges { node { " + q.node + " } } pageInfo { hasNextPage endCursor } } } }";
               std::string textAnswer;
               for (std::size_t r = 0; r < reps; ++r)
               {
                  start      = clock::now();
                  auto reply = t.http<HttpReply>(HttpRequestBuilder{}.auth_bearer(token).post(trade, "/graphql", GraphQLBody{text}));
                  auto took  = us(start);
                  std::printf("TD G text %s %d %lld %zu %d\n", q.name.c_str(), first, took, reply.body.size(), int(reply.status));
                  if (r == 0)
                     textAnswer.assign(reply.body.begin(), reply.body.end());
               }
               if (answers)
                  std::printf("TD GA text %s %d %s\n", q.name.c_str(), first, textAnswer.c_str());
               if (!schema)
                  continue;
               start         = clock::now();
               auto compiled = psio::graphql::pql::compile(*schema, text, {.handlers = &handlers});
               auto compileUs = us(start);
               if (!compiled)
               {
                  std::printf("TD G pql %s %d NOT-COMPILED %s\n", q.name.c_str(), first, esc(compiled.error().to_string()).c_str());
                  continue;
               }
               auto body = compiled->request();
               if (!body)
               {
                  std::printf("TD G pql %s %d NO-REQUEST %s\n", q.name.c_str(), first, esc(body.error()).c_str());
                  continue;
               }
               for (std::size_t r = 0; r < reps; ++r)
               {
                  start      = clock::now();
                  auto reply = t.http<HttpReply>(HttpRequestBuilder{}.auth_bearer(token).post(trade, "/pql", PqlBody{*body}));
                  auto took  = us(start);
                  start      = clock::now();
                  auto json  = psio::graphql::pql::read_answer(*schema, *compiled, reply.body, {.handlers = &handlers});
                  auto readUs = us(start);
                  std::printf("TD G pql %s %d %lld %zu %d %lld %lld %zu %zu\n", q.name.c_str(), first, took, reply.body.size(),
                              int(reply.status), compileUs, readUs, json ? json->size() : 0, body->size());
                  if (r == 0 && !json)
                     std::printf("TD G pql %s %d UNREADABLE %s\n", q.name.c_str(), first, esc(json.error()).c_str());
                  if (r == 0 && answers && json)
                     std::printf("TD GA pql %s %d %s\n", q.name.c_str(), first, json->c_str());
               }
            }
         std::fflush(stdout);
      }

      // Rows of a connection, counted page by page (first: 100) by the occurrences of one field's name
      std::size_t countRows(const std::string& root, const std::string& field, const std::string& args, const std::string& one,
                            const std::optional<std::string>& token)
      {
         std::size_t rows = 0;
         std::string after;
         for (int page = 0; page < 100000; ++page)
         {
            std::string q = "{ " + root + " { " + field + "(" + args + ", first: 100" +
                            (after.empty() ? "" : ", after: \"" + after + "\"") + ") { edges { node { " + one +
                            " } } pageInfo { hasNextPage endCursor } } } }";
            auto a = gql(trade, q, token);
            std::string needle = "\"" + one + "\":";
            for (auto p = a.find(needle); p != std::string::npos; p = a.find(needle, p + 1))
               ++rows;
            if (a.find("\"hasNextPage\":true") == std::string::npos)
               break;
            auto p = a.find("\"endCursor\":\"");
            if (p == std::string::npos)
               break;
            p += 13;
            after = a.substr(p, a.find('"', p) - p);
         }
         return rows;
      }

      // to-noah/0183: the index's rows against the actions that should have made them (a request that ran out of gas
      // leaves a row missing). One history row per successful action of trade, one trades row per take that traded
      // (every take of the measured stream trades).
      void countIndex(const std::map<std::string, std::size_t>& okMarket, const std::map<std::string, std::size_t>& okOther,
                      std::size_t takes)
      {
         t.finishBlock();
         t.startBlock();
         t.finishBlock();
         t.startBlock();
         auto rows = countRows("public", "trades", "market: 1", "legs", std::nullopt);
         std::printf("TD C trades rows %zu expected %zu %s\n", rows, takes, rows == takes ? "ok" : "DIFFERENT");
         for (auto a : accounts)
         {
            if (!logins.count(a))
               logins[a] = t.login(a, trade);
            std::optional<std::string> token = logins[a];
            auto root = "me(user: \"" + a.str() + "\")";
            auto m1   = countRows(root, "history", "market: 1", "kind", token);
            auto m0   = countRows(root, "history", "market: 0", "kind", token);
            auto e1   = okMarket.count(a.str()) ? okMarket.at(a.str()) : 0;
            auto e0   = okOther.count(a.str()) ? okOther.at(a.str()) : 0;
            std::printf("TD C history %s market1 rows %zu expected %zu %s; market0 rows %zu, actions without a market %zu, all %zu\n",
                        a.str().c_str(), m1, e1, m1 == e1 ? "ok" : "DIFFERENT", m0, e0, e0 + e1);
         }
         std::fflush(stdout);
      }

      void bench(const std::vector<Line>& lines)
      {
         std::map<std::string, std::size_t> okMarket, okOther;
         std::size_t                        okTakes = 0;
         std::vector<std::string>           groupNames;
         std::string                        groupSender;
         using clock = std::chrono::steady_clock;
         std::string label = "none";
         std::size_t per = 1, inBlock = 0, okInBlock = 0;
         bool        splitLines = env("TRADE_SPLIT", "0") != "0";   // TD S <label> <action> <us of the push> <service>=<ns own time> #calls:<service>=<n>
         (void)t.takeEvents();
         auto endBlock = [&]
         {
            if (!inBlock)
               return;
            auto start = clock::now();
            t.finishBlock();
            auto us = std::chrono::duration_cast<std::chrono::microseconds>(clock::now() - start).count();
            std::size_t ev = 0;
            for (const auto& e : t.takeEvents())
               if (e.service == trade)
                  ++ev;
            std::printf("TD F %s %zu %zu %lld %zu\n", label.c_str(), inBlock, okInBlock, (long long)us, ev);
            t.startBlock();
            inBlock = okInBlock = 0;
         };
         std::vector<Action> group;
         std::string         groupAction;
         std::size_t         perTx = 1;
         auto flush = [&]
         {
            if (group.empty())
               return;
               auto trx   = t.makeTransaction(std::move(group), 2);
               group.clear();
               auto start = clock::now();
               auto trace = t.pushTransaction(trx);
               auto us    = std::chrono::duration_cast<std::chrono::microseconds>(clock::now() - start).count();
               long long ns = 0;
               std::string fin = "-";
               for (const auto& a : trace.actionTraces)
               {
                  ns += a.totalTime.count();
                  finishTx(a, fin);
               }
               std::printf("TD T %s %s %lld %lld %s %s\n", label.c_str(), groupAction.c_str(), (long long)us, ns,
                              trace.error ? ("ERR " + esc(*trace.error)).c_str() : "ok", fin.c_str());
               if (splitLines)
               {
                  std::map<std::string, long long> parts;
                  for (const auto& a : trace.actionTraces)
                     split(a, parts);
                  std::string text;
                  for (const auto& [k, v] : parts)
                     text += " " + k + "=" + std::to_string(v);
                  // to-noah/0180 (2): what the test program itself spends around the host call, measured apart: packing the
                  // transaction as pushTransaction does, and packing + unpacking a trace of this size
                  auto t0     = clock::now();
                  auto packed = psio::to_pssz(trx);
                  auto t1     = clock::now();
                  auto ptrace = psio::to_pssz(trace);
                  auto t2     = clock::now();
                  auto again  = psio::from_pssz<TransactionTrace>(ptrace);
                  auto t3     = clock::now();
                  auto nsOf   = [](auto a, auto b) { return (long long)std::chrono::duration_cast<std::chrono::nanoseconds>(b - a).count(); };
                  text += " #t:packTx=" + std::to_string(nsOf(t0, t1)) + " #t:packTrace=" + std::to_string(nsOf(t1, t2)) +
                          " #t:unpackTrace=" + std::to_string(nsOf(t2, t3)) + " #t:txBytes=" + std::to_string(packed.size()) +
                          " #t:traceBytes=" + std::to_string(ptrace.size() + (again.actionTraces.size() & 0));
                  std::printf("TD S %s %s %lld%s\n", label.c_str(), groupAction.c_str(), (long long)us, text.c_str());
               }
               ++inBlock;
               if (!trace.error)
               {
                  ++okInBlock;
                  for (const auto& name : groupNames)
                  {
                     if (name == "credit")
                        continue;
                     if (name == "deposit" || name == "withdraw")
                        ++okOther[groupSender];
                     else
                        ++okMarket[groupSender];
                     if (name == "take")
                        ++okTakes;
                  }
               }
               groupNames.clear();
            if (per && inBlock >= per)
               endBlock();
         };
         for (std::size_t n = 1; n < lines.size(); ++n)
         {
            const auto& l = lines[n];
            if (l.sender == "label")
            {
               flush();
               endBlock();
               label = l.action;
               per   = static_cast<std::size_t>(l.a.at(0));
               perTx = l.a.size() > 1 && l.a[1] > 0 ? static_cast<std::size_t>(l.a[1]) : 1;
               continue;
            }
            if (l.sender == "bench")
            {
               flush();
               endBlock();
               if (l.action == "queries")
                  benchQueries(static_cast<std::size_t>(l.a.at(0)));
               continue;
            }
            // to-noah/0179: `perTx` actions of one sender in one transaction
            if (!group.empty() && (group.front().sender != AccountNumber{l.sender}))
               flush();
            group.push_back(action(l));
            groupNames.push_back(l.action);
            groupSender = l.sender;
            groupAction = l.action;
            if (group.size() >= perTx)
               flush();
         }
         flush();
         endBlock();
         if (env("TRADE_INDEX_WASM").size() && env("TRADE_COUNT", "1") != "0")
            countIndex(okMarket, okOther, okTakes);
         queries = false;
         state(lines.size() - 1);
         std::fflush(stdout);
      }

      void play(const std::vector<Line>& lines, std::size_t every)
      {
         using clock = std::chrono::steady_clock;
         for (std::size_t n = 1; n < lines.size(); ++n)
         {
            const auto& l = lines[n];
            (void)t.takeEvents();
            auto trx   = t.makeTransaction({action(l)}, 2);
            auto start = clock::now();
            auto trace = t.pushTransaction(trx);
            auto us    = std::chrono::duration_cast<std::chrono::microseconds>(clock::now() - start).count();
            // Amendment 11: the time of the block this action is in, whole seconds (the candles' clock)
            auto status = t.kvGet<StatusRow>(StatusRow::db, statusKey()).value();
            auto secs   = std::chrono::duration_cast<std::chrono::seconds>(status.current.time.time_since_epoch()).count();
            std::string out = "{\"n\":" + std::to_string(n) + ",\"action\":\"" + l.action + "\",\"us\":" + std::to_string(us) +
                              ",\"time\":" + std::to_string((long long)secs);
            if (trace.error)
               out += ",\"error\":\"" + esc(*trace.error) + "\"";
            else
            {
               auto r = retval(trace);
               if (l.action == "create")
               {
                  auto id = psio::from_pssz<std::uint32_t>(r);
                  markets = std::max(markets, id);
                  out += ",\"result\":" + std::to_string(id);
               }
               else if (l.action == "place")
                  out += ",\"result\":" + std::to_string(psio::from_pssz<std::uint64_t>(r));
               else if (l.action == "take")
               {
                  auto x = psio::from_pssz<TakeResult>(r);
                  out += ",\"result\":{\"base\":" + std::to_string(x.base) + ",\"quote\":" + std::to_string(x.quote) +
                         ",\"fee\":" + std::to_string(x.fee) + ",\"order\":" + std::to_string(x.order) + "}";
               }
               else
                  out += ",\"result\":null";
            }
            t.finishBlock();
            out += ",\"events\":[";
            bool first = true;
            for (const auto& e : t.takeEvents())
            {
               if (e.service != trade)
                  continue;
               auto ev   = psio::from_pssz<UiEvent>(e.event);
               auto body = ev.body.decode();
               unsigned bit = 0;
               while (bit < 56 && !((body.type >> bit) & 1))
                  ++bit;
               std::string aud = "?";
               if (auto* k = std::get_if<EventKey>(&ev.audience))
                  aud = k->isPublic() ? "public" : "key";
               else if (auto* r = std::get_if<EventReaders>(&ev.audience))
               {
                  aud.clear();
                  for (auto acc : r->accounts)
                     aud += (aud.empty() ? "" : ",") + acc.str();
               }
               auto j = eventJson(bit, body.data);
               j.insert(1, "\"kindOfEvent\":" + std::to_string(e.kind) + ",\"audience\":\"" + aud + "\",");
               out += (first ? "" : ",") + j;
               first = false;
            }
            out += "]}";
            std::printf("TD A %s\n", out.c_str());
            // with candles: a gap of two hours now and then, so that the series have gaps and more than one long candle
            if (candles && n % 211 == 0)
               t.startBlock(std::int64_t{7200} * 1000);
            else
               t.startBlock();
            if ((every && n % every == 0) || n + 1 == lines.size())
               state(n);
         }
         std::fflush(stdout);
      }
   };
}  // namespace

static void run(bool bench)
{
   auto path = env("TRADE_SCENARIO");
   REQUIRE(!path.empty());
   auto   lines = readScenario(path);
   REQUIRE(!lines.empty());
   REQUIRE(lines[0].sender == "setup");
   Line setup;
   setup.raw.push_back(lines[0].action);
   setup.a.push_back(std::strtoll(lines[0].action.c_str(), nullptr, 10));
   for (std::size_t i = 0; i < lines[0].raw.size(); ++i)
   {
      setup.raw.push_back(lines[0].raw[i]);
      setup.a.push_back(lines[0].a[i]);
   }
   Driver d;
   d.queries = env("TRADE_QUERIES", "1") != "0";
   d.candles = env("TRADE_CANDLES", "0") != "0";
   d.pages   = env("TRADE_A15", "0") != "0";
   d.install();
   d.fund(setup);
   if (bench)
      d.bench(lines);
   else
      d.play(lines, std::strtoull(env("TRADE_EVERY", "1").c_str(), nullptr, 10));
}

TEST_CASE("play a scenario against the build that was given", "[.][conform]")
{
   run(false);
}

TEST_CASE("measure a stream against the build that was given", "[.][bench]")
{
   run(true);
}
