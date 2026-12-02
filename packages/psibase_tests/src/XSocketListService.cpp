#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/serveGraphQL.hpp>

using namespace psibase;

struct SocketListService : psibase::Service
{
   std::optional<HttpReply> serveSys(const HttpRequest& request);
};
PSIO_REFLECT(SocketListService, method(serveSys, request))
PSIBASE_REFLECT_TABLES(SocketListService)

namespace
{

   struct QueryRoot
   {
      auto sockets() const
      {
         checkoutSubjective();
         auto table = Table<SocketRow, &SocketRow::fd>{SocketRow::db,
                                                       psio::encode(psio::key{}, socketTable)};
         return table.getIndex<0>();
      }
   };
   PSIO_REFLECT(QueryRoot, method(sockets))
   PSIO_TYPE_ATTRS(QueryRoot, psio::graphql::name_as{"Query"})

}  // namespace

std::optional<HttpReply> SocketListService::serveSys(const HttpRequest& request)
{
   // A local, privileged service that is not x-run tries to say which
   // account a run is posted for (gofractally/psibase#2368). It can open
   // nativeSession; the node refuses the row from its code, so the write
   // aborts this request and the reply below is never sent.
   if (request.path() == "/run-origin")
   {
      Native::sessionDirect(KvMode::readWrite)
          .open<RunOriginTable>()
          .put(RunOriginRow{0, AccountNumber{"alice"}});
      return HttpReply{.contentType = "text/plain", .body = {'w', 'r', 'i', 't', 't', 'e', 'n'}};
   }
   if (auto reply = serveGraphQL(request, QueryRoot{}))
   {
      return reply;
   }
   return {};
}

PSIBASE_DISPATCH(SocketListService)
