// `trade` on a test chain: the three services as they are installed, the
// token service as it is at head, the events as a node would deliver them,
// the index service on its index thread, and the queries over HTTP.

#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/UiEvent.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/Db.hpp>
#include <services/system/SetCode.hpp>
#include <services/system/HttpServer.hpp>
#include <services/user/Tokens.hpp>
#include <services/user/Trade.hpp>
#include <services/user/TradeChain.hpp>
#include <services/user/TradeWire.hpp>

using namespace psibase;
using namespace UserService;
using namespace UserService::TradeNs;

namespace
{
   using u64 = std::uint64_t;
   using u32 = std::uint32_t;

   /// An event as a node holds it: who may read it, which event, its data
   struct Seen
   {
      bool               everyone = false;
      std::vector<u64>   readers;
      unsigned           bit = 0;
      std::vector<char>  data;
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

   struct Fixture
   {
      DefaultTestChain t;
      AccountNumber    alice{"alice"}, bob{"bob"}, carol{"carol"};
      u32              base = 0, quote = 0;

      Fixture()
      {
         install(Trade::service, "Trade.wasm", 0);
         // (privileged only so that it can read the index thread's database
         // where the chain's `db` does not have the rule for it yet)
         install(Trade::queryService, "RTrade.wasm", CodeRow::isPrivileged);
         install(Trade::indexService, "TradeIndex.wasm", 0);
         REQUIRE(t.from(Trade::service)
                     .to<SystemService::HttpServer>()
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
      void install(AccountNumber account, const char* file, u64 flags)
      {
         using namespace SystemService;
         const auto creator = account == Trade::service ? Accounts::service : Trade::service;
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
      void setAside(AccountNumber a, u32 token, u64 amount)
      {
         REQUIRE(t.from(a)
                     .to<Tokens>()
                     .transfer(token, TokensAddress::own(a),
                               TokensAddress::held(a, Trade::service, Trade::setAside),
                               Quantity{amount}, Memo{""}, std::vector<std::uint8_t>{},
                               std::uint8_t{0}, std::uint8_t{0})
                     .succeeded());
      }
      void fund(AccountNumber a, u32 token, u64 amount)
      {
         setAside(a, token, amount);
         REQUIRE(as(a).deposit(token, amount).succeeded());
      }
      u64 outside(AccountNumber a, u32 token)
      {
         return t.from(a).to<Tokens>().getBalance(token, a).returnVal().value;
      }
      u64 holding(u32 token) { return outside(Trade::service, token); }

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
               out.push_back(decode(e));
         return out;
      }
   };

   std::string hex(std::span<const char> bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       out;
      for (unsigned char b : bytes)
      {
         out += digits[b >> 4];
         out += digits[b & 15];
      }
      return out;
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

TEST_CASE("chain: first walk", "[chain0]")
{
   Fixture f;
   f.fund(f.alice, f.base, 2'000'000'000);
   f.fund(f.alice, f.quote, 200'000'000'000);
   f.fund(f.bob, f.quote, 1'000'000'000'000);
   f.fund(f.carol, f.base, 1'000'000'000);
   CHECK(f.holding(f.base) == 3'000'000'000);

   auto m = f.as(f.alice).create(f.base, f.quote, 1'000'000'000, 100'000'000'000).returnVal();
   CHECK(m == 1);
   auto out = f.as(f.bob).take(m, buy, 5'000'000, Price{801, -3}, false).returnVal();
   CHECK((out.base == 624'414 && out.quote == 62'480'414 && out.fee == 62'481 && out.order == 0));
   auto first = f.as(f.carol).place(m, ask, 801, -3, 300'000).returnVal();
   CHECK(first == 1);
   out = f.as(f.bob).take(m, buy, 200'000, std::nullopt, false).returnVal();
   CHECK((out.base == 200'000 && out.quote == 20'025'000 && out.fee == 20'025));
   CHECK(f.as(f.carol).claim(first).succeeded());
   CHECK(f.as(f.carol).claim(first).failed("nothing done"));
   CHECK(f.as(f.bob).withdraw(f.base, 824'414).succeeded());
   CHECK(f.outside(f.bob, f.base) == (u64{1} << 59) + 824'414);

   for (const auto& e : f.events())
      std::printf("event %u %s %s\n", e.bit,
                  e.everyone ? "everyone" : AccountNumber{e.readers.at(0)}.str().c_str(),
                  hex(e.data).c_str());
   f.t.startBlock();
   for (auto text : {
            "{ public { market(id: 1) { id base quote poolBase poolQuote shares feeBase feeQuote } } }",
            "{ public { markets { edges { node { id poolBase } cursor } pageInfo { hasNextPage } } } }",
            "{ public { levels(market: 1, side: 1) { edges { node { m x generation remaining shares acc } cursor } } } }",
            "{ public { trades(market: 1) { edges { node { market side base quote fee poolBase legs } cursor } } } }",
        })
      std::printf("%s\n -> %s\n", text, f.query(text).c_str());
   for (auto text : {
            "{ me(user: \"carol\") { balances { edges { node { token amount } } } } }",
            "{ me(user: \"carol\") { orders(market: 1) { edges { node { id market side m x generation shares acc0 taken remaining claimable open } } } } }",
            "{ me(user: \"carol\") { history(market: 1) { edges { node { account market kind token amount base quote fee order } } } } }",
            "{ me(user: \"carol\") { history(market: 0) { edges { node { account market kind token amount base quote fee order } } } } }",
            "{ me(user: \"alice\") { poolShares { edges { node { market shares } } } } }",
        })
      std::printf("%s\n -> %s\n", text, f.queryAs(f.carol, text).c_str());
   std::printf("alice: %s\n",
               f.queryAs(f.alice, "{ me(user: \"alice\") { poolShares { edges { node { market shares } } } } }").c_str());
   std::printf("nobody: %s\n",
               f.query("{ me(user: \"alice\") { poolShares { edges { node { market shares } } } } }").c_str());
}
