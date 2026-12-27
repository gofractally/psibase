#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/Actor.hpp>
#include <psibase/Rpc.hpp>

#include <optional>
#include <string>
#include <string_view>

namespace psibase
{
   /// What other services call of `ipfs+1`, the query service of the file
   /// store (`packages/user/Ipfs`, which is Rust; this is its `serveSite`
   /// action as C++ sees it).
   struct IpfsSiteInterface
   {
      static constexpr auto service = AccountNumber{"ipfs+1"};

      /// The name, given to `serveSite`, of an account's site when it has
      /// no query service to say otherwise. It is no path of the account's
      /// files: it names the folder the account's code entry of the site's
      /// kind names, which the file store serves only while it holds that
      /// folder as the account's published one.
      static constexpr std::string_view siteFolder = "site";
      /// On every reply from a site folder: the folder's id.
      static constexpr std::string_view versionHeader = "Psibase-Site-Version";

      /// `request` answered as `account`'s website from the folder
      /// `folder` names: `site` is the folder the account's code entry
      /// names (served only while the file store holds it as published: a
      /// 404 that says so where it does not), any other name a path of the
      /// account's files. Nothing: nothing there.
      std::optional<HttpReply> serveSite(AccountNumber account,
                                         std::string   folder,
                                         HttpRequest   request);

      /// As `serveSite`, files only: the folder's single-page setting
      /// (`_spa`) is not used, so a path that names no file is the site's
      /// 404 and never its `index.html`. What the http service asks where
      /// an account's registered server has no answer.
      std::optional<HttpReply> serveSiteFiles(AccountNumber account,
                                              std::string   folder,
                                              HttpRequest   request);
   };
   PSIO_REFLECT(IpfsSiteInterface,
                method(serveSite, account, folder, request),
                method(serveSiteFiles, account, folder, request))

   /// Serve an app's static files from a folder of its files in the file store
   ///
   /// A query service calls this from `serveSys` with the folder (under its
   /// app's files in the `ipfs` service, e.g. `"site"` or `"releases/v2"`)
   /// that holds the app's pages: the document root is a setting the query
   /// service holds. A new version of the pages is uploaded to another
   /// folder and goes live when the query service names it: in the
   /// transaction that sets the query service's code, the pages and the
   /// service change together.
   ///
   /// The app is the one the request's host names (`<app>.<network>`). The
   /// reply has the content type the file's name says, the file's content
   /// id as its `ETag` (and `304` to a matching `If-None-Match`), the
   /// content policy `sites` gives a site by default (or the folder's own
   /// `_csp` file), and `Psibase-Site-Version`: the folder's id. A path
   /// ending in `/` is the folder's `index.html`; with a `_spa` file in the
   /// folder, so is a path without an extension that names nothing.
   ///
   /// Returns nothing where the folder is not there, or has nothing at that
   /// path and no `index.html` of its own. Needs the `Ipfs` package.
   inline std::optional<HttpReply> serveSite(const HttpRequest& request, std::string_view folder)
   {
      auto dot = request.host.find('.');
      if (dot == std::string::npos)
         return std::nullopt;
      std::string_view name{request.host.data(), dot};
      AccountNumber    app{name};
      if (!isAccountName(name))
         return std::nullopt;
      return to<IpfsSiteInterface>(IpfsSiteInterface::service)
          .serveSite(app, std::string{folder}, request);
   }
}  // namespace psibase
