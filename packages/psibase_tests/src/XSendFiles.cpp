#include <optional>
#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/api.hpp>
#include <psibase/dispatch.hpp>
#include <string>

/// A node-local service that keeps files in the node's file store and
/// answers with whatever send-file header a test asks for, for tests of a
/// reply whose body is stretches of files (Rpc.hpp, HttpFilesReply).
///
/// PUT /file/<name>: the body becomes the file <name>.
/// GET or HEAD /send: the reply has no body and the header
/// `X-Psibase-Send-File` with the value of the request's `X-Stretches`, as
/// it is (POST /send: with the request's body); its content type is the request's `X-Type` if there is one, and
/// it carries `X-Kept: yes` and `Cache-Control: no-store`. A request's
/// `X-Again` is a second such header after those. What the header
/// may say is the HTTP service's and the node's to decide, not this one's.
struct XSendFiles : psibase::Service
{
   static constexpr auto             service = psibase::AccountNumber{"x-sendfile"};
   std::optional<psibase::HttpReply> serveSys(psibase::HttpRequest request);
};
PSIO_REFLECT(XSendFiles, method(serveSys, request))
PSIBASE_REFLECT_TABLES(XSendFiles)

std::optional<psibase::HttpReply> XSendFiles::serveSys(psibase::HttpRequest request)
{
   auto path = request.path();
   if (request.method == "PUT" && path.starts_with("/file/"))
   {
      auto name = std::string{path.substr(6)};
      bool kept =
          psibase::raw::fileAppend(name.data(), name.size(), request.body.data(),
                                   request.body.size()) == 0 &&
          psibase::raw::fileCommit(name.data(), name.size(), name.data(), name.size()) == 0;
      return psibase::HttpReply{.status      = kept ? psibase::HttpStatus::ok
                                                    : psibase::HttpStatus::badRequest,
                                .contentType = "text/plain"};
   }
   if ((request.method == "GET" || request.method == "HEAD" || request.method == "POST") &&
       path == "/send")
   {
      // (a long list does not fit a request's head: POST carries it as
      // the body)
      auto stretches = request.method == "POST"
                           ? std::string_view{request.body.data(), request.body.size()}
                           : request.getHeader("x-stretches").value_or("");
      auto type      = request.getHeader("x-type").value_or("");
      psibase::HttpReply reply{
          .contentType = std::string{type},
          .headers     = {{std::string{psibase::sendFileHeader}, std::string{stretches}},
                          {"X-Kept", "yes"},
                          {"Cache-Control", "no-store"}},
      };
      // (X-Again: the header a second time, with that value)
      if (auto again = request.getHeader("x-again"))
         reply.headers.push_back({std::string{psibase::sendFileHeader}, std::string{*again}});
      return reply;
   }
   return {};
}

PSIBASE_DISPATCH(XSendFiles)
