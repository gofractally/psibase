#include <services/local/XPackages.hpp>

#include <psibase/dispatch.hpp>
#include <psibase/serveGraphQL.hpp>
#include <services/local/XAdmin.hpp>
#include <services/local/XHttp.hpp>

using namespace psibase;
using namespace LocalService;
using UserService::PackageKey;

namespace
{
   struct Query
   {
      auto installed(psio::graphql::key_range<std::string> range,
                     psio::graphql::page_args              page) const
      {
         using Page = psio::graphql::result<
             psio::graphql::connection<psio::shared_pssz<LocalPackage>>>;
         std::optional<Page> result;
         PSIBASE_SUBJECTIVE_TX
         {
            result.emplace(psio::graphql::paginate(
                IndexView{XPackages{}.open<LocalPackagesTable>().getIndex<0>()}, range, page,
                allRows));
         }
         return std::move(*result);
      }
   };
   PSIO_REFLECT(Query, method(installed, range, page))

   HttpReply error(const HttpRequest& req, HttpStatus status, std::string_view msg)
   {
      return HttpReply{.status      = status,
                       .contentType = "application/html",
                       .body        = std::vector(msg.begin(), msg.end()),
                       .headers     = adminCors(req)};
   }
}  // namespace

std::optional<psibase::HttpReply> XPackages::serveSys(psibase::HttpRequest        request,
                                                      std::optional<std::int32_t> socket)
{
   check(getSender() == XHttp::service, "Wrong sender");

   // Before the check: see adminPreflight
   if (request.method == "OPTIONS")
      return adminPreflight(request, "GET, POST, OPTIONS");

   if (auto reply = to<XAdmin>().checkAuth(request, socket))
      return reply;
   auto target = request.path();
   if (target == "/preinstall" || target == "/prerm")
   {
      if (request.method != "POST")
         return HttpReply::methodNotAllowed(request);
      if (request.contentType != "application/json")
      {
         return error(request, HttpStatus::unsupportedMediaType,
                      "Content-Type must be application/json\n");
      }
      auto package      = psio::from_ijson<LocalPackage>(request.body);
      if (!site_files::cidOf(package.handle))
         return error(request, HttpStatus::badRequest,
                      "the handle of the package file is not a content id\n");
      auto pendingTable = open<PendingLocalPackagesTable>();
      // Built before the body, which may run again and would then put a
      // row of moved-from members.
      PendingLocalPackage pending{
          .name        = std::move(package.name),
          .version     = std::move(package.version),
          .description = std::move(package.description),
          .depends     = std::move(package.depends),
          .accounts    = std::move(package.accounts),
          .services    = std::move(package.services),
          .exports     = std::move(package.exports),
          .handle      = package.handle,
          .removing    = target == "/prerm",
      };
      PSIBASE_SUBJECTIVE_TX
      {
         pendingTable.put(pending);
      }
      return HttpReply{.headers = adminCors(request)};
   }
   else if (target == "/postinstall" || target == "/postrm")
   {
      if (request.method != "POST")
         return HttpReply::methodNotAllowed(request);
      if (request.contentType != "application/json")
      {
         return error(request, HttpStatus::unsupportedMediaType,
                      "Content-Type must be application/json\n");
      }
      auto package      = psio::from_ijson<LocalPackage>(request.body);
      if (!site_files::cidOf(package.handle))
         return error(request, HttpStatus::badRequest,
                      "the handle of the package file is not a content id\n");
      auto table        = open<LocalPackagesTable>();
      auto pendingTable = open<PendingLocalPackagesTable>();
      PSIBASE_SUBJECTIVE_TX
      {
         auto pending = pendingTable.get(std::tie(package.name, package.version, package.handle));
         if (pending)
            pendingTable.remove(*pending);
         if (target == "/postrm")
            table.erase(package.name);
         else
            table.put(package);
      }
      return HttpReply{.headers = adminCors(request)};
   }
   else if (auto result = serveGraphQL(request, Query{}))
   {
      for (auto& header : adminCors(request))
         result->headers.push_back(std::move(header));
      return result;
   }
   return {};
}

PSIBASE_DISPATCH(XPackages)
