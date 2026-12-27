// A package that keeps its site in Files (`site-store = "files"`: its pages
// are under site/<account>/ in the archive) is installed with its pages by
// a chain the C++ tester boots: PackagedService::storeSite sends the
// chunks, trees and folders and then the switch, in one transaction:
// setPath("/site", id), the account's own setcode.setEntry that names the
// folder, and ipfs.followEntry (gofractally/psibase#3374: the file store
// serves an account's pages only while what it holds as published is what
// the account's code entry names, so without the last two this test's
// front page is 404). Tokens is such a package.
#include <psibase/DefaultTestChain.hpp>
#include <psibase/Rpc.hpp>

#include <catch2/catch_all.hpp>

using namespace psibase;

TEST_CASE("a site kept in Files is installed at boot")
{
   DefaultTestChain t{DefaultTestChain::defaultPackages(), true};

   auto get = [&](std::string target, bool brotli)
   {
      HttpRequest request{
          .host   = "tokens.psibase.io",
          .method = "GET",
          .target = std::move(target),
      };
      if (brotli)
         request.headers.push_back({"Accept-Encoding", "br"});
      return t.http(request);
   };
   auto header = [](const HttpReply& reply, std::string_view name) -> std::string
   {
      for (const auto& h : reply.headers)
         if (std::ranges::equal(h.name, name, [](char a, char b)
                                { return std::tolower(a) == std::tolower(b); }))
            return h.value;
      return {};
   };

   // The front page: stored compressed, sent as it is stored
   auto page = get("/", true);
   CHECK(static_cast<int>(page.status) == 200);
   CHECK(header(page, "Content-Encoding") == "br");
   CHECK(page.contentType.starts_with("text/html"));
   CHECK(!page.body.empty());
   // A client that does not take Brotli is told so
   CHECK(static_cast<int>(get("/", false).status) == 406);
   // The client plugin, the largest file of the site
   auto plugin = get("/client/client-plugin.wasm", true);
   CHECK(static_cast<int>(plugin.status) == 200);
   CHECK(plugin.contentType == "application/wasm");
   CHECK(header(plugin, "Content-Encoding") == "br");
   CHECK(plugin.body.size() > 100000);
   // What is not in the site is not found
   CHECK(static_cast<int>(get("/no-such-file.js", true).status) == 404);
}
