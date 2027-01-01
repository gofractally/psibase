#include "PqlOnly.hpp"

#include <psibase/dispatch.hpp>
#include <psibase/servePql.hpp>
#include <services/system/HttpServer.hpp>
#include <string>

using namespace psibase;
using namespace SystemService;

struct PqlOnlyQuery
{
   std::string word() const { return "answered"; }
};
PSIO_REFLECT(PqlOnlyQuery, method(word))

void PqlOnly::failSchemaRead(bool fails)
{
   Tables{getReceiver()}.open<SchemaReadTable>().put(SchemaRead{.fails = fails});
}

std::optional<HttpReply> PqlOnly::serveSys(HttpRequest                  req,
                                           std::optional<std::int32_t>  socket,
                                           std::optional<AccountNumber> user)
{
   check(getSender() == HttpServer::service, "Wrong sender");
   if (req.path() == "/pql-schema")
   {
      auto row = Tables{getReceiver(), KvMode::read}.open<SchemaReadTable>().get({});
      if (row && row->fails)
         return HttpReply{.status = HttpStatus::serviceUnavailable, .contentType = "text/plain"};
   }
   return servePql(req, PqlOnlyQuery{});
}

PSIBASE_DISPATCH(PqlOnly)
