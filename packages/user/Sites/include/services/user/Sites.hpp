#pragma once

#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <string_view>

namespace SystemService
{
   using SitesContentKey = std::tuple<psibase::AccountNumber, std::string>;
   struct SitesContentRow
   {
      psibase::AccountNumber     account         = {};
      std::string                path            = {};
      std::string                contentType     = {};
      psibase::Checksum256       contentHash     = {};
      std::optional<std::string> contentEncoding = std::nullopt;
      std::optional<std::string> csp             = std::nullopt;

      using Key = psibase::CompositeKey<&SitesContentRow::account, &SitesContentRow::path>;
   };
   PSIO_REFLECT(SitesContentRow,
                account,
                path,
                attr(contentType, utf8),
                contentHash,
                attr(contentEncoding, utf8),
                attr(csp, utf8))
   using SitesContentTable = psibase::Table<SitesContentRow, SitesContentRow::Key{}>;
   PSIO_REFLECT_TYPENAME(SitesContentTable)

   struct SitesDataRow
   {
      psibase::Checksum256 hash;
      std::vector<char>    data;
   };
   PSIO_REFLECT(SitesDataRow, hash, data)

   /// The public UI event the service emits (gofractally/psibase#2311) when
   /// the file a site serves at a path is stored, replaced or removed. It
   /// says what the service's query already tells anybody who asks, so that
   /// whoever keeps a copy of a site's files (the supervisor keeps plugins)
   /// knows when one is stale without asking for each of them.
   struct SiteFileChanged
   {
      /// The event bit of this event among the service's
      static constexpr std::uint64_t eventBit = 1;

      psibase::AccountNumber site;
      /// Empty: some file of the site changed, and the path was too long
      /// to fit in an event
      std::string path;
      /// All zeros: the file was removed
      psibase::Checksum256 contentHash = {};
   };
   PSIO_REFLECT(SiteFileChanged, site, path, contentHash)

   using SitesDataTable = psibase::Table<SitesDataRow, &SitesDataRow::hash>;
   PSIO_REFLECT_TYPENAME(SitesDataTable)

   struct SitesDataRefRow
   {
      psibase::Checksum256 hash;
      std::uint32_t        refs;
   };
   PSIO_REFLECT(SitesDataRefRow, hash, refs)

   using SitesDataRefTable = psibase::Table<SitesDataRefRow, &SitesDataRefRow::hash>;
   PSIO_REFLECT_TYPENAME(SitesDataRefTable)

   struct SiteConfigRow
   {
      psibase::AccountNumber                account;
      bool                                  spa          = false;
      bool                                  cache        = true;
      std::optional<std::string>            globalCsp    = std::nullopt;
      std::optional<psibase::AccountNumber> proxyAccount = std::nullopt;
   };
   PSIO_REFLECT(SiteConfigRow, account, spa, cache, attr(globalCsp, utf8), proxyAccount)
   using SiteConfigTable = psibase::Table<SiteConfigRow, &SiteConfigRow::account>;
   PSIO_REFLECT_TYPENAME(SiteConfigTable)

   /// Decompress content
   ///
   /// `DecompressorInterface` is implemented by services that can decompress content
   /// with a specific encoding.
   ///
   /// Decompressor services should not inherit from this struct,
   /// instead they should define actions with matching signatures.
   ///
   /// The `sites` service uses decompressor services who implement this interface to
   /// decompress content when the client's accepted encodings do not include the
   /// content's encoding.
   struct DecompressorInterface
   {
      /// Decompresses content compressed with some algorithm
      std::vector<char> decompress(const std::vector<char>& content);
   };
   PSIO_REFLECT(DecompressorInterface, method(decompress, content))

   /// Provide web hosting
   ///
   /// This service provides web hosting to all accounts. It is the default server that handles
   /// hosting of the [`data`](../specifications/data-formats/package.md) items specified in psibase packages.
   ///
   /// See [psibase CLI docs](../run-infrastructure/cli/psibase.md) for details on how to upload files and directories.
   ///
   /// After files are uploaded, the site is available at `http://$ACCOUNT.$DOMAIN`
   class Sites : psibase::Service
   {
     public:
      static constexpr auto service = psibase::AccountNumber("sites");
      using Tables                  = psibase::
          ServiceTables<SitesContentTable, SiteConfigTable, SitesDataTable, SitesDataRefTable>;

      /// The page served, with a 404 status, to browsers visiting subdomains without a site
      static constexpr std::string_view defaultPage = "/common/default-pages/index.html";

      /// Serves a request by looking up the content uploaded to the specified subdomain
      ///
      /// If no content matches a request whose `Accept` header weighs `text/html` above
      /// `text/plain` (as browser navigations do), and the subdomain has no `/index.html` and
      /// no proxy, the common-api service's `defaultPage` is served with a 404 status. Other
      /// requests that match no content are not handled.
      auto serveSys(psibase::HttpRequest        request,
                    std::optional<std::int32_t> socket) -> std::optional<psibase::HttpReply>;

      /// Stores content accessible at the caller's subdomain
      void storeSys(std::string                path,
                    std::string                contentType,
                    std::optional<std::string> contentEncoding,
                    std::vector<char>          content);

      /// Adds a hard-link to a file. The file must already exist.
      void hardlink(std::string                path,
                    std::string                contentType,
                    std::optional<std::string> contentEncoding,
                    psibase::Checksum256       contentHash);

      /// Removes content from the caller's subdomain
      void remove(std::string path);

      /// Checks whether a request for content on a site at the given path is valid (such a request will not produce a 404).
      ///
      /// Note: For single-page applications, static assets (e.g. 'style.css') can be checked normally. However, all other assets
      /// are routed client-side, so a route like `/page1` is considered a valid route as long as the SPA serves a root document.
      bool isValidPath(psibase::AccountNumber site, std::string path);

      /// The size in bytes of the stored content with this hash, or nothing if no
      /// content with this hash is stored. A service that is given a file by its hash
      /// can check the size without the content passing through it.
      std::optional<std::uint32_t> getSize(psibase::Checksum256 contentHash);

      /// Get file properties for a given site and path
      std::optional<SitesContentRow> getProps(psibase::AccountNumber site, std::string path);

      /// Get raw file data from a site, optionally decompressing it.
      ///
      /// Aborts if the file is not found.
      ///
      /// If the file has no encoding, or decompression is not requested, the raw data is returned.
      /// Otherwise, the data is decompressed. This action aborts if no decompressor is available
      /// for the file's encoding.
      std::vector<char> getData(psibase::AccountNumber site, std::string path, bool decompress);

      /// Enables/disables single-page application mode.
      /// When enabled, all content requests return the root document.
      void enableSpa(bool enable);

      /// Sets the Content Security Policy for the specified path (or "*" for a global CSP).
      /// If a specific CSP is set, it takes precedence over the global CSP.
      /// If no specific or global CSP is set, a strict default CSP is used.
      ///
      /// A custom CSP completely replaces the default for the content it covers —
      /// policies are not merged — so it must be a complete policy, not just the
      /// directives being loosened. Prefer enumerating hosts (e.g. `invite.{{root}}`)
      /// over wildcards.
      ///
      /// The CSP string may include the keyword `{{root}}`, which is replaced
      /// with the root domain (including port when present),
      /// e.g. `psibase.localhost:8080` or `example.com`. Use this for
      /// subdomain-scoped sources such as `connect-src 'self' {{root}} tokens.{{root}}`
      /// so the same policy works wherever the app is served, without
      /// hardcoding hosts.
      void setCsp(std::string path, std::string csp);

      /// Deletes the Content Security Policy for the specified path (or "*" for the global CSP).
      void deleteCsp(std::string path);

      /// Enables/disables HTTP caching of responses (Enabled by default)
      /// Cache strategy:
      /// - `If-None-Match` header is checked against the hash of the content
      /// - The hash is stored in the `ETag` header
      /// - If the hash matches, a 304 Not Modified response is returned
      /// - If the hash does not match, the new content is returned with an updated `ETag` header
      void enableCache(bool enable);

      /// When `serveSys` looks up a path on the caller's site, and no file matches (after SPA and
      /// index rules), it tries the same path on `proxy`'s uploaded content, then on that site's
      /// proxy if configured, and so on.
      ///
      /// Files that exist on the caller's site always take precedence.
      ///
      ///  A proxy chain must not contain a cycle or `setProxy` aborts.
      void setProxy(psibase::AccountNumber proxy);

      /// Removes the proxy fallback for the caller's site. No-op if none is set.
      void clearProxy();

     private:
      bool                              useCache(const psibase::AccountNumber& account);
      std::optional<psibase::HttpReply> serveSitesApp(const psibase::HttpRequest& request);
      std::string                       getCspHeader(const std::optional<SitesContentRow>& content,
                                                     const psibase::AccountNumber&         account,
                                                     std::string_view rootDomain);
   };

   PSIO_REFLECT(
       Sites,
       method(serveSys, request, socket),
       method(storeSys, path, attr(contentType, utf8), attr(contentEncoding, utf8), content),
       method(hardlink, path, attr(contentType, utf8), attr(contentEncoding, utf8), contentHash),
       method(remove, path),
       method(isValidPath, site, path),
       method(getSize, contentHash),
       method(getProps, site, path),
       method(getData, site, path, decompress),
       method(enableSpa, enable),
       method(setCsp, path, attr(csp, utf8)),
       method(deleteCsp, path),
       method(enableCache, enable),
       method(setProxy, proxy),
       method(clearProxy))

   PSIBASE_REFLECT_TABLES(Sites, Sites::Tables)
}  // namespace SystemService
