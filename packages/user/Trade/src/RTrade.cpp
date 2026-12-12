// The query service of `trade`: GraphQL text on `/graphql` and pql on
// `/pql` and `/pql-schema`, from one root.

#include <psibase/Rpc.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/psibase.hpp>
#include <psibase/serveGraphQL.hpp>
#include <psio/graphql/pql.hpp>
#include <services/system/HttpServer.hpp>
#include <services/user/Trade.hpp>

namespace UserService
{
   namespace TradeNs
   {
      using namespace psibase;

      struct Market
      {
         std::uint32_t id    = 0;
         std::uint32_t base  = 0;
         std::uint32_t quote = 0;
         u128          wide  = 0;
      };
      PSIO_REFLECT(Market, id, base, quote, wide)

      struct Public
      {
         std::optional<Market> market(std::uint32_t id) const { return Market{id, 1, 2, 3}; }
         auto markets(std::optional<std::int32_t> first, std::optional<std::string> after) const
             -> psio::graphql::connection<Market>
         {
            psio::graphql::connection_builder<Market> out;
            return std::move(out).finish(false, false);
         }
      };
      PSIO_REFLECT(Public, method(market, id), method(markets, first, after))

      struct Me
      {
         AccountNumber user;
         std::uint64_t probe() const { return user.value; }
      };
      PSIO_REFLECT(Me, attr(user, psio::graphql::hidden), method(probe))

      struct Query
      {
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
