#include <cstdint>
#include <optional>
#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/dispatch.hpp>
#include <psio/json.hpp>
#include <services/system/HttpServer.hpp>

using namespace psibase;
using namespace SystemService;

struct GetUser : psibase::Service
{
   std::optional<HttpReply> serveSys(HttpRequest req,
                                     std::optional<std::int32_t>  socket,
                                     std::optional<AccountNumber> user)
   {
      check(getSender() == HttpServer::service, "Wrong sender");
      HttpReply           result{.contentType = "application/json"};
      psio::to_ijson(user, result.body);
      // The same answer under a few more paths, each with headers of its
      // own: for the cases that hold the node to what it adds to an
      // answer, and to what it leaves alone, by the answer's headers.
      const auto path = req.path();
      if (path == "/kept")
         result.headers = {{"Cache-Control", "max-age=60"}};
      else if (path == "/not-kept")
         result.headers = {{"Cache-Control", "no-store"}};
      else if (path == "/tagged")
         result.headers = {{"ETag", "\"1\""}, {"Cache-Control", "no-store"}};
      // Two `Cache-Control` headers: a client is sent the last of them
      else if (path == "/kept-by-the-last")
         result.headers = {{"Cache-Control", "no-store"}, {"Cache-Control", "max-age=60"}};
      else if (path == "/not-kept-by-the-last")
         result.headers = {{"Cache-Control", "max-age=60"}, {"Cache-Control", "no-store"}};
      // `no-store` inside a quoted string: no directive, only the text of
      // one
      else if (path == "/kept-with-a-quoted-word")
         result.headers = {{"Cache-Control", "public, max-age=60, ext=\"a, no-store, b\""}};
      else if (path == "/unchanged")
      {
         result.status = HttpStatus::notModified;
         result.body.clear();
      }
      else if (path == "/exposes")
         result.headers = {{"Access-Control-Allow-Origin", "*"},
                           {"Access-Control-Expose-Headers", "Psibase-Site-Version"}};
      // A header that is the node's to set and no service's
      else if (path == "/sets-the-sign")
         result.headers = {{"WWW-Authenticate", "Bearer error=\"invalid_token\""}};
      return result;
   }
};
PSIO_REFLECT(GetUser, method(serveSys, req, socket, user))
PSIBASE_REFLECT_TABLES(GetUser)

PSIBASE_DISPATCH(GetUser)
