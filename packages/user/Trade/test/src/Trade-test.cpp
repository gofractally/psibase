#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/schema.hpp>
#include <psibase/serveGraphQL.hpp>
#include <psio/graphql/pql.hpp>
#include <psio/graphql/pql_client.hpp>
#include <services/user/Trade.hpp>

using namespace psibase;
using namespace UserService::TradeNs;

namespace
{
   // A root of the same shape as the query service's: a member named
   // `public` (a C++ keyword, so renamed), a personal root that refuses
   // another user, a 128-bit field and a connection.
   struct ProbeMarket
   {
      std::uint32_t id    = 0;
      std::uint64_t pool  = 0;
      u128          wide  = 0;
   };
   PSIO_REFLECT(ProbeMarket, id, pool, wide)

   struct ProbePublic
   {
      std::optional<ProbeMarket> market(std::uint32_t id) const
      {
         return ProbeMarket{id, 1'000'000'000, (u128{1} << 100) + 5};
      }
      auto markets(std::optional<std::int32_t> first, std::optional<std::string> after) const
          -> psio::graphql::connection<ProbeMarket>
      {
         psio::graphql::connection_builder<ProbeMarket> out;
         for (std::uint32_t i = 1; i <= 3 && i <= static_cast<std::uint32_t>(first.value_or(100)); ++i)
         {
            char key[4] = {0, 0, 0, static_cast<char>(i)};
            out.add(ProbeMarket{i, i * 10, i}, key);
         }
         return std::move(out).finish(false, first.value_or(100) < 3);
      }
   };
   PSIO_REFLECT(ProbePublic, method(market, id), method(markets, first, after))

   struct ProbeMe
   {
      AccountNumber user;
      std::uint64_t balance() const { return 42; }
   };
   PSIO_REFLECT(ProbeMe, attr(user, psio::graphql::hidden), method(balance))

   struct ProbeQuery
   {
      std::optional<AccountNumber> user;
      ProbePublic                  public_;
      auto me(AccountNumber user) const -> psio::graphql::result<ProbeMe>
      {
         if (!this->user || *this->user != user)
            return psio::graphql::fail("permission denied");
         return ProbeMe{user};
      }
   };
   PSIO_REFLECT(ProbeQuery,
                attr(user, psio::graphql::hidden),
                attr(public_, psio::graphql::name_as{"public"}),
                method(me, user))
   PSIO_TYPE_ATTRS(ProbeQuery, psio::graphql::name_as{"Query"})

   std::string graphql(const ProbeQuery& root, std::string_view text)
   {
      std::string out;
      psio::graphql::schema<ProbeQuery>::run(root, text, out, psio::graphql::request{}, {});
      return out;
   }

   std::string pql(const ProbeQuery& root, std::string_view text)
   {
      namespace p = psio::graphql::pql;
      using Api   = p::service<ProbeQuery>;
      auto bytes  = Api::schema_bytes();
      auto schema = p::read_schema(bytes);
      REQUIRE(schema.has_value());
      // Account names and the platform's other own types, as a pql client
      // has to be told them
      static const auto handlers = psibase::psibase_types();
      auto query = p::compile(*schema, text, {.handlers = &handlers});
      if (!query.has_value())
         FAIL(std::string(text) + ": " + query.error().message);
      auto request = query->request();
      REQUIRE(request.has_value());
      auto answer = Api::answer(root, *request);
      auto json   = p::read_answer(*schema, *query, answer, {.handlers = &handlers});
      REQUIRE(json.has_value());
      return *json;
   }
}  // namespace

TEST_CASE("probe: one root answers GraphQL text and pql alike", "[pql]")
{
   ProbeQuery alice{AccountNumber{"alice"}, {}};
   ProbeQuery nobody{std::nullopt, {}};

   auto sdl = psio::graphql::schema<ProbeQuery>::sdl();
   INFO(sdl);
   CHECK(sdl.find("public: ProbePublic!") != std::string::npos);
   CHECK(sdl.find("me(user: AccountNumber!)") != std::string::npos);

   for (auto text : {
            "{ public { market(id: 7) { id pool wide } } }",
            "{ public { markets(first: 2) { edges { node { id pool wide } cursor } pageInfo { hasNextPage endCursor } } } }",
            "{ me(user: \"alice\") { balance } }",
        })
   {
      auto a = graphql(alice, text);
      auto b = pql(alice, text);
      INFO(text);
      INFO(a);
      INFO(b);
      CHECK(a == b);
      CHECK(a.find("\"errors\"") == std::string::npos);
   }
   // Another user's personal root is an error in both, not an empty answer
   auto a = graphql(nobody, "{ me(user: \"alice\") { balance } }");
   auto b = pql(nobody, "{ me(user: \"alice\") { balance } }");
   INFO(a);
   INFO(b);
   CHECK(a.find("permission denied") != std::string::npos);
   CHECK(b.find("permission denied") != std::string::npos);
   // What the two forms weigh
   namespace p = psio::graphql::pql;
   auto schema = p::read_schema(p::service<ProbeQuery>::schema_bytes());
   auto query  = p::compile(*schema, "{ public { market(id: 7) { id pool wide } } }", {});
   auto answer = p::service<ProbeQuery>::answer(alice, *query->request());
   auto text   = graphql(alice, "{ public { market(id: 7) { id pool wide } } }");
   printf("probe: text answer %zu bytes: %s\n", text.size(), text.c_str());
   printf("probe: pql request %zu bytes, pql answer %zu bytes\n", query->request()->size(),
          answer.size());
}
