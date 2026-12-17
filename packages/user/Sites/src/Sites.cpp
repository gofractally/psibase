#include "services/user/Sites.hpp"

#include <boost/algorithm/string.hpp>
#include <psibase/HttpHeaders.hpp>
#include <psibase/Rpc.hpp>
#include <psibase/UiEvent.hpp>
#include <psibase/api.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/serveActionTemplates.hpp>
#include <psibase/serveGraphQL.hpp>
#include <psibase/servePackAction.hpp>
#include <psibase/serveSimpleUI.hpp>
#include <psio/to_hex.hpp>

#include <algorithm>
#include <cctype>
#include <regex>
#include <services/system/Accounts.hpp>
#include <services/system/HttpServer.hpp>
#include <set>

using namespace psibase;

namespace SystemService
{
   namespace
   {
      template <typename T>
      bool contains(const std::vector<T>& vec, const T& value)
      {
         return std::find(vec.begin(), vec.end(), value) != vec.end();
      }

      std::vector<std::string> split(const std::string& str, char delimiter)
      {
         std::vector<std::string> tokens;
         for (auto&& part : str | std::views::split(delimiter))
         {
            tokens.emplace_back(ToLower{}(std::string(part.begin(), part.end())));
         }
         return tokens;
      }

      bool isSubdomain(const psibase::HttpRequest& req, std::string_view rootHost)
      {
         return req.host.size() > rootHost.size() + 1  //
                && req.host.ends_with(rootHost)        //
                && req.host[req.host.size() - rootHost.size() - 1] == '.';
      }

      AccountNumber getTargetService(const HttpRequest& req, std::string_view rootHost)
      {
         if (!isSubdomain(req, rootHost))
            abortMessage("Sites app only handles subdomains");

         return AccountNumber(req.host.substr(0, req.host.size() - rootHost.size() - 1));
      }

      // Checks for an extension to determine if it is a static asset
      bool isStaticAsset(const std::string& target)
      {
         auto last_slash_pos = target.find_last_of('/');
         return target.find('.', last_slash_pos) != target.npos;
      }

      // Remove query parameters from the target
      std::string normalizeTarget(const std::string& t)
      {
         std::string target = t;
         auto        pos    = target.find('?');
         if (pos != target.npos)
            target.resize(pos);
         return target;
      }

      /*
        Strict baseline. Apps with additional needs (supervisor, prompt pages,
        Docs) override it via setCsp; see doc/src/default-apps/sites.md.

        CSP strings (default or user-defined via setCsp) may include the
        keyword `{{root}}`, which is replaced with the root domain including
        port when present (e.g. psibase.localhost:8080 or example.com).
        See expandCspKeywords. Host sources are written scheme-relative so
        the same policy works over http (local dev) and https (production).

        style-src:
          * `unsafe-inline` is needed for runtime-injected <style> tags
            (e.g. the shared chart component)
        img-src:
          * `data:` for generated identicons and inline app icons
          * `profiles.{{root}}/avatar/` (prefix match) for user avatars,
            served by the profiles service
          * `ipfs.{{root}}/ipfs/` (prefix match) for files of the content
            store shown as images: a token's icon is one
            (`https://ipfs.<network>/ipfs/<content id>`)
          * `branding.{{root}}` for the network logo
        connect-src:
          * `'self'` covers the app's own /graphql and RPC endpoints, the
            same-origin /common endpoints, and same-origin websockets
          * `profiles.{{root}}` and `tokens.{{root}}` are granted by default
            because shared UI pieces (profiles, tokens) fetch
            them from nearly every app; both expose only public data and
            writes require signed transactions.
            Apps that fetch any other service's subdomain directly must opt
            in via setCsp with an explicit host list (e.g. `invite.{{root}}`);
            no subdomain wildcard is granted by default
        frame-src:
          * only the supervisor may be embedded (hidden iframe used by apps)
        frame-ancestors:
          * `'self'` blocks cross-origin embedding (clickjacking defense);
            prompt pages override this to allow the supervisor
      */
      const std::string DEFAULT_CSP_HEADER =                //
          "default-src 'self';"                             //
          "script-src 'self';"                              //
          "style-src 'self' 'unsafe-inline';"               //
          "img-src 'self' data: profiles.{{root}}/avatar/ ipfs.{{root}}/ipfs/ branding.{{root}};"  //
          "font-src 'self';"                                //
          "connect-src 'self' profiles.{{root}} tokens.{{root}};"  //
          "frame-src supervisor.{{root}};"                  //
          "frame-ancestors 'self';"                         //
          "base-uri 'none';"                                //
          "form-action 'self';"                             //
          "object-src 'none';"                              //
          ;

      // Root domain for CSP host sources: rootHost + optional port.
      // Scheme-relative so the same policy works over http (local) and https.
      std::string cspRootDomain(std::string_view rootHost, const HttpRequest& req)
      {
         std::string root{rootHost};
         root.append(hostHeaderPortSuffix(req));
         return root;
      }

      // Replace `{{root}}` with the active root domain.
      std::string expandCspKeywords(std::string csp, std::string_view rootDomain)
      {
         boost::replace_all(csp, "{{root}}", rootDomain);
         return csp;
      }

      // Accepted content encodings
      constexpr std::string_view validEncodings[] = {
          // KEEP SORTED
          "br",
          "gzip",
      };
      static_assert(std::ranges::is_sorted(validEncodings));

      // Content-coding-identifier, e.g. "br", "gzip", etc.
      using cci = std::string;
      // The account that holds the service code implementing the DecompressorInterface
      using decompressor_account                                              = std::string;
      const std::array<std::pair<cci, decompressor_account>, 1> decompressors = {
          {{"br", "brotli-svc"}}  //
      };

      // Parses the encoding into a pair of encoding identifier and quality
      // Example: "  br  ;   q=0.901   "
      // Returns: Some(pair("br", 901))
      std::pair<std::string, uint16_t> parseEncoding(const std::string& encoding)
      {
         // Overview:
         //    Split by semicolon
         //    Trim each part of trailing/leading whitespace
         //    Parse the quality value as a float between 0 and 1
         //    Convert the quality value into a uint between 0 and 1000 for comparison

         auto parts = split(encoding, ';');
         if (parts.empty())
         {
            check(false, "Invalid encoding: " + encoding);
         }

         std::string identifier = parts[0];
         boost::algorithm::trim(identifier);
         float quality = 1.0f;
         if (parts.size() > 1)
         {
            auto q = parts[1];
            boost::algorithm::trim(q);
            if (!q.starts_with("q="))
            {
               check(false, "Invalid encoding q value for: " + identifier);
            }

            q.erase(0, 2);

            // Use regex to match the q value specified in rfc 7231:
            // qvalue = ( "0" [ "." 0*3DIGIT ] )
            //        / ( "1" [ "." 0*3("0") ] )
            std::regex qualityRegex(R"(^(0(\.[0-9]{0,3})?|1(\.0{0,3})?)$)");
            if (!std::regex_match(q, qualityRegex))
            {
               check(false, "Invalid value for q: " + q);
            }

            char* end;
            float parsedQuality = std::strtof(q.c_str(), &end);
            if (*end != '\0')
            {
               check(false, "Invalid value for q: " + q);
            }

            quality = parsedQuality;
         }

         // Convert quality into a uint between 0 and 1000
         return std::make_pair(identifier, static_cast<uint16_t>(quality * 1000));
      }

      std::vector<std::string> clarify_accepted_encodings(
          const std::vector<std::string>& accepted_encodings)
      {
         // Any encodings specified with ;q=0 are being explicitly rejected by the client. Remove them.
         // Any other quality values should be ignored, as we do not support server side compression.
         // If identity is not explicitly rejected, ensure it's assumed to be supported.
         //
         // Justification on ignoring qvalues from RFC 7231:
         //   "Note: Most HTTP/1.0 applications do not recognize or obey qvalues
         //   associated with content-codings.  This means that qvalues might
         //   not work..."
         std::vector<std::string> rejected;
         std::vector<std::string> encodings;
         for (const auto& encoding : accepted_encodings)
         {
            auto [identifier, quality] = parseEncoding(encoding);

            if (quality == 0)
            {
               rejected.push_back(identifier);
               continue;
            }

            encodings.push_back(identifier);
         }

         // If identity was not already added
         if (!contains<std::string>(encodings, "identity"))
         {
            // And it was not explicitly rejected
            if (!contains<std::string>(rejected, "identity") &&
                !contains<std::string>(rejected, "*"))
            {
               // Add it
               encodings.push_back("identity");
            }
         }

         return encodings;
      }

      std::optional<std::string> get_decompressor(const std::string& encoding)
      {
         auto it = std::find_if(decompressors.begin(), decompressors.end(),
                                [encoding](const auto& pair) { return pair.first == encoding; });
         if (it == decompressors.end())
            return std::nullopt;
         return it->second;
      }

      /// Gets the value of a request header.
      /// The specified header is not case-sensitive.
      std::optional<std::string> get_header_value(const HttpRequest& request,
                                                  const std::string& name)
      {
         auto it =
             std::find_if(request.headers.begin(), request.headers.end(),
                          [name](const HttpHeader& header) { return iequal(header.name, name); });
         if (it == request.headers.end())
            return std::nullopt;
         return it->value;
      }

      HttpReply make406(std::string_view message)
      {
         return HttpReply{
             .status      = HttpStatus::notAcceptable,
             .contentType = "text/plain",
             .body        = std::vector<char>(message.begin(), message.end()),
             .headers     = allowCors(),
         };
      }

      // The header's form of a content's version: an entity tag is quoted.
      std::string entityTag(const std::string& version)
      {
         return "\"" + version + "\"";
      }

      // Whether If-None-Match names this version: `*`, or a list in which
      // one tag is it. A weak tag counts (the comparison for If-None-Match
      // is the weak one), and so does the bare value, which is what this
      // service sent before it quoted its tags. (gofractally/psibase#2361)
      bool shouldCache(const HttpRequest& request, const std::string& version)
      {
         auto ifNoneMatch = get_header_value(request, "If-None-Match");
         if (!ifNoneMatch)
            return false;
         std::string_view rest = *ifNoneMatch;
         while (true)
         {
            auto             comma = rest.find(',');
            std::string_view tag   = rest.substr(0, comma);
            while (!tag.empty() && (tag.front() == ' ' || tag.front() == '\t'))
               tag.remove_prefix(1);
            while (!tag.empty() && (tag.back() == ' ' || tag.back() == '\t'))
               tag.remove_suffix(1);
            if (tag == "*")
               return true;
            if (tag.starts_with("W/"))
               tag.remove_prefix(2);
            if (tag.size() >= 2 && tag.front() == '"' && tag.back() == '"')
               tag = tag.substr(1, tag.size() - 2);
            if (tag == version)
               return true;
            if (comma == std::string_view::npos)
               return false;
            rest.remove_prefix(comma + 1);
         }
      }

      struct VersionQuery
      {
         std::string v;
         PSIO_REFLECT(VersionQuery, v)
      };

      // A bundler's content hash in a file name: "/assets/index-DiwrgTda.js".
      // The name, before its extension, ends in '-' or '.' and eight
      // characters of the base64url alphabet with a digit or an upper case
      // letter among them, and the file is under an "assets" directory.
      bool hasHashedName(std::string_view path)
      {
         if (path.find("/assets/") == std::string_view::npos)
            return false;
         auto name = path.substr(path.rfind('/') + 1);
         auto dot  = name.rfind('.');
         if (dot == std::string_view::npos)
            return false;
         auto stem = name.substr(0, dot);
         if (stem.size() < 10)
            return false;
         char separator = stem[stem.size() - 9];
         if (separator != '-' && separator != '.')
            return false;
         bool mixed = false;
         for (char c : stem.substr(stem.size() - 8))
         {
            bool digit = c >= '0' && c <= '9';
            bool upper = c >= 'A' && c <= 'Z';
            bool lower = c >= 'a' && c <= 'z';
            if (!digit && !upper && !lower && c != '_' && c != '-')
               return false;
            mixed = mixed || digit || upper;
         }
         return mixed;
      }

      // Whether the URL of a request names the content it is answered with,
      // so that the answer can be kept and used again without asking: either
      // `?v=<ETag>` with the ETag of the content, or a hashed file name.
      // (gofractally/psibase#2291)
      // A hashed name counts only for the file stored under that name, not
      // for a page served in its place.
      bool namesContent(const HttpRequest&     request,
                        std::string_view       path,
                        const SitesContentRow& content,
                        const std::string&     etag)
      {
         // A version is hex, and is read without regard to case: the ETag
         // spells it in capitals, /plugin-hashes does not.
         if (request.target.find('?') != std::string::npos)
         {
            auto v = request.query<VersionQuery>().v;
            if (v.size() == etag.size() &&
                std::ranges::equal(v, etag, [](unsigned char a, unsigned char b)
                                   { return std::toupper(a) == std::toupper(b); }))
               return true;
         }
         return content.path == path && hasHashedName(path);
      }

      constexpr const char* revalidate = "no-cache";
      // Not "public": a site may be behind the sign-in gate.
      constexpr const char* keepForever = "max-age=31536000, immutable";

      void decRef(Sites::Tables& tables, SitesDataRefTable& refsTable, const Checksum256& hash)
      {
         auto prevRefs = refsTable.get(hash);
         check(prevRefs.has_value(), "Invariant failure: missing ref count");
         if (--prevRefs->refs == 0)
         {
            tables.open<SitesDataTable>().erase(hash);
            refsTable.remove(*prevRefs);
         }
         else
         {
            refsTable.put(*prevRefs);
         }
      }

      // returns true if the link target exists
      void fileChanged(AccountNumber site, std::string path, const Checksum256& contentHash)
      {
         // A path that would not fit is left out, not refused: storing a
         // file does not fail because of the notice about it.
         if (path.size() > maxUiEventData - 64)
            path.clear();
         auto data = psio::to_pssz(
             SiteFileChanged{.site = site, .path = std::move(path), .contentHash = contentHash});
         emitPublicUiEvent(SiteFileChanged::eventBit, data);
      }

      bool linkImpl(Sites::Tables&             tables,
                    std::string                path,
                    std::string                contentType,
                    std::optional<std::string> contentEncoding,
                    psibase::Checksum256       contentHash)
      {
         auto table = tables.template open<SitesContentTable>();

         check(path.starts_with('/'), "Path doesn't begin with /");

         if (contentEncoding)
         {
            check(std::ranges::binary_search(validEncodings, *contentEncoding),
                  "Unsupported content encoding");
         }

         bool exists;

         // Update reference counts
         std::optional<SitesContentRow> prev =
             table.getIndex<0>().get(std::tuple(getSender(), path));
         if (prev)
         {
            if (prev->contentHash != contentHash)
            {
               auto refsTable = tables.open<SitesDataRefTable>();
               decRef(tables, refsTable, prev->contentHash);
               auto refs = refsTable.get(contentHash)
                               .value_or(SitesDataRefRow{.hash = contentHash, .refs = 0});
               exists = refs.refs > 0;
               ++refs.refs;
               refsTable.put(refs);
            }
            else
            {
               exists = true;
            }
         }
         else
         {
            auto            refsTable = tables.open<SitesDataRefTable>();
            SitesDataRefRow refs      = refsTable.get(contentHash)
                                       .value_or(SitesDataRefRow{.hash = contentHash, .refs = 0});
            exists = refs.refs > 0;
            ++refs.refs;
            refsTable.put(refs);
         }

         fileChanged(getSender(), path, contentHash);

         SitesContentRow row{
             .account         = getSender(),
             .path            = std::move(path),
             .contentType     = std::move(contentType),
             .contentHash     = contentHash,
             .contentEncoding = std::move(contentEncoding),
             // A path's policy belongs to the path, not to one stored
             // version of its file: storing the file again keeps it, removing
             // the file removes it, and only setCsp and deleteCsp change it
             // (gofractally/psibase#2369).
             .csp = prev ? std::move(prev->csp) : std::nullopt,
         };
         table.put(row);

         return exists;
      }

      // A site's configuration is one row. Serving a file needs several of
      // its fields (SPA, proxy, policy, caching): the row is read once per
      // site a request touches and handed to whatever needs it.
      std::optional<SiteConfigRow> getSiteConfig(const psibase::AccountNumber& account)
      {
         return Sites::Tables{getReceiver(), KvMode::read}.open<SiteConfigTable>().get(account);
      }

      std::optional<psibase::AccountNumber> getProxy(const std::optional<SiteConfigRow>& siteConfig)
      {
         if (!siteConfig || !siteConfig->proxyAccount)
         {
            return std::nullopt;
         }

         return *siteConfig->proxyAccount;
      }

      // A site and its configuration, as read
      struct SiteAndConfig
      {
         psibase::AccountNumber       account;
         std::optional<SiteConfigRow> config;
      };

      // Whether `path` of `site` can be a row at all. A row's key is the
      // table's prefix, the index, the account and the path, and the node
      // refuses a key longer than a key may be (128 bytes at most:
      // nativeTables.hpp) with an error, for a read as for a write. So
      // nothing was ever stored at a longer path: it is asked of no table,
      // and is simply not there (the caller's not-found, never the node's
      // error for the whole request).
      bool canBeARow(psibase::AccountNumber site, const std::string& path)
      {
         constexpr std::size_t maxKeySize = 128;
         // (As Table.hpp makes it: tablePrefix, then the index's byte, then the key.)
         auto key = psio::encode(psio::key{}, std::tuple{Sites::service, std::uint16_t{0}});
         key.push_back(0);
         psio::to_key(SitesContentKey{site, path}, key);
         return key.size() <= maxKeySize;
      }

      // Looks for `target` on `site`, then along its proxy chain. `site` comes
      // in as the site asked, with its configuration, and is left as the last
      // site looked on, with that site's configuration: when content is
      // found, the site it was found on.
      std::optional<SitesContentRow> getContentRow(SiteAndConfig& site, const std::string& target)
      {
         auto index = Sites::Tables{getReceiver(), KvMode::read}
                          .open<SitesContentTable>()
                          .getIndex<0>();
         auto row = [&](psibase::AccountNumber account,
                        const std::string&     path) -> std::optional<SitesContentRow>
         {
            if (!canBeARow(account, path))
               return std::nullopt;
            return index.get(SitesContentKey{account, path});
         };

         while (true)
         {
            std::optional<SitesContentRow> content;

            if (site.config && site.config->spa)
            {
               auto t  = isStaticAsset(target) ? target : "/index.html";
               content = row(site.account, t);
            }
            else
            {
               content = row(site.account, target);
               if (!content)
               {
                  auto t  = target.ends_with('/') ? target : target + '/';
                  content = row(site.account, t + "index.html");
               }
            }

            if (content)
            {
               return content;
            }

            auto proxyTarget = getProxy(site.config);
            if (!proxyTarget)
            {
               return std::nullopt;
            }
            site = SiteAndConfig{*proxyTarget, getSiteConfig(*proxyTarget)};
         }
      }

      std::optional<SitesContentRow> getContentRow(const psibase::AccountNumber& account,
                                                   const std::string&            target)
      {
         SiteAndConfig site{account, getSiteConfig(account)};
         return getContentRow(site, target);
      }

      // Whether the client prefers HTML over the plain-text 404. Subresource loads, fetch(), and CLI
      // clients send */* or no Accept header, which weighs both equally, so they get plain text.
      bool prefersHtml(const HttpRequest& request)
      {
         return acceptWeight(request.headers, "text", "html") >
                acceptWeight(request.headers, "text", "plain");
      }

      // The page to serve, with a 404 status, when a request matches none of `account`'s content.
      // `hasProxy`: whether `account`'s configuration names a proxy.
      std::optional<SitesContentRow> getDefaultPage(const psibase::AccountNumber& account,
                                                    const HttpRequest&            request,
                                                    bool                          hasProxy)
      {
         if (!prefersHtml(request) || account == Sites::service ||
             account == HttpServer::commonApiService || hasProxy)
         {
            return std::nullopt;
         }

         auto index = Sites::Tables{getReceiver(), KvMode::read}
                          .open<SitesContentTable>()
                          .getIndex<0>();

         if (index.get(SitesContentKey{account, "/index.html"}))
         {
            return std::nullopt;
         }

         return index.get(
             SitesContentKey{HttpServer::commonApiService, std::string(Sites::defaultPage)});
      }

      std::vector<char> getRawData(const SitesContentRow& row)
      {
         auto table = Sites::Tables{Sites::service, KvMode::read}.open<SitesDataTable>();
         auto value = table.get(row.contentHash);
         check(value.has_value(), "Invariant failure: file content missing");
         return value->data;
      }

      std::vector<char> getUncompressedContent(const std::vector<char>& content,
                                               const std::string&       encoding)
      {
         auto decompressor = get_decompressor(encoding);
         check(decompressor.has_value(), "Decompression of this content is not supported.");

         auto decompressorAccount = AccountNumber{*decompressor};
         check(to<Accounts>().exists(decompressorAccount),
               "[Fallback decompression error] Decompressor account not found");
         return to<DecompressorInterface>(decompressorAccount).decompress(content);
      }

   }  // namespace

   std::optional<HttpReply> Sites::serveSys(HttpRequest request, std::optional<std::int32_t> socket)
   {
      auto rootHost = to<HttpServer>().rootHost(request.host);
      if (request.host.size() < rootHost.size())
      {
         check(false, "request host invalid: \"" + request.host + "\"");
      }

      auto account = getTargetService(request, rootHost);

      // Override target service for common api requests
      if (request.target.starts_with(HttpServer::commonApiPrefix))
      {
         account = HttpServer::commonApiService;
      }

      if (request.method == "GET" || request.method == "HEAD")
      {
         Tables tables{getReceiver(), KvMode::read};
         auto   target = request.path();

         // The site's configuration is read once and used for everything
         // serving the file needs of it.
         SiteAndConfig site{account, getSiteConfig(account)};
         bool          hasProxy = getProxy(site.config).has_value();

         auto content  = getContentRow(site, target);
         bool notFound = false;
         if (!content)
         {
            content  = getDefaultPage(account, request, hasProxy);
            notFound = content.has_value();
         }

         if (content)
         {
            // The configuration of the site the content belongs to. Finding
            // the content left it in `site`; a page served in place of a
            // missing file is another site's, whose configuration is read
            // if it is needed.
            auto contentConfig = [&]() -> const std::optional<SiteConfigRow>&
            {
               if (site.account != content->account)
                  site = SiteAndConfig{content->account, getSiteConfig(content->account)};
               return site.config;
            };

            std::string cspHeader = DEFAULT_CSP_HEADER;
            if (content->csp.has_value())
            {
               cspHeader = *content->csp;
            }
            else if (const auto& config = contentConfig(); config && config->globalCsp)
            {
               cspHeader = *config->globalCsp;
            }
            cspHeader = expandCspKeywords(std::move(cspHeader), cspRootDomain(rootHost, request));
            auto etag = psio::to_hex(content->contentHash.data(), content->contentHash.data() + 8);

            bool caching = false;
            if (!notFound)
            {
               const auto& config = contentConfig();
               caching            = !config || config->cache;
            }
            const char* cacheControl =
                caching && namesContent(request, target, *content, etag) ? keepForever : revalidate;

            if (caching && shouldCache(request, etag))
            {
               // https://issues.chromium.org/issues/40132719
               // Chrome bug - Devtools still shows 200 status code sometimes
               return HttpReply{
                   .status  = HttpStatus::notModified,
                   .headers = {{"ETag", entityTag(etag)},
                               {"Vary", "Accept-Encoding"},
                               {"Content-Security-Policy", cspHeader},
                               {"Cache-Control", cacheControl},
                               {"Access-Control-Allow-Origin", "*"},
                               {"Access-Control-Allow-Methods", "GET, OPTIONS, HEAD"},
                               {"Access-Control-Allow-Headers", "*"}},
               };
            }

            auto reply = HttpReply{
                .status      = notFound ? HttpStatus::notFound : HttpStatus::ok,
                .contentType = content->contentType,
                .headers     = {{"Content-Security-Policy", cspHeader},
                                {"Cache-Control", cacheControl},
                                {"Access-Control-Allow-Origin", "*"},
                                {"Access-Control-Allow-Methods", "GET, OPTIONS, HEAD"},
                                {"Access-Control-Allow-Headers", "*"}},
            };

            // The body, its encoding or a refusal depends on what encodings
            // the request takes; a page served in place of a missing file
            // also depends on what the request accepts.
            if (notFound)
            {
               reply.headers.push_back({"Vary", "Accept, Accept-Encoding"});
            }
            else
            {
               reply.headers.push_back({"Vary", "Accept-Encoding"});
               reply.headers.push_back({"ETag", entityTag(etag)});
               // Readable by a page of another origin, so that whoever
               // keeps a copy of the file (the supervisor keeps plugins)
               // knows which version the bytes it was given are.
               reply.headers.push_back({"Access-Control-Expose-Headers", "ETag"});
            }

            if (request.method != "HEAD")
            {
               reply.body = getRawData(*content);
            }

            // RFC 7231
            // "A request without an Accept-Encoding header field implies that the
            // user agent has no preferences regarding content-codings.
            //
            // ...If a non-empty Accept-Encoding header field is present in a request and
            // none of the available representations for the response have a content
            // coding that is listed as acceptable, the origin server SHOULD send a
            // response without any content coding unless the identity coding is
            // indicated as unacceptable.""
            auto acceptEncoding = get_header_value(request, "Accept-Encoding");
            if (acceptEncoding)
            {
               auto acceptedEncodings = split(*acceptEncoding, ',');
               acceptedEncodings      = clarify_accepted_encodings(acceptedEncodings);

               auto is_accepted = [&acceptedEncodings](const std::string& e) {  //
                  return contains<std::string>(acceptedEncodings, e);
               };

               if (!content->contentEncoding)
               {
                  if (!is_accepted("identity"))
                  {
                     return make406(
                         "Requested encoding not supported. Requested content uses "
                         "identity encoding.");
                  }
               }
               else  // Requested content has an encoding
               {
                  const auto encoding = *content->contentEncoding;
                  if (is_accepted(encoding))
                  {
                     reply.headers.push_back({"Content-Encoding", encoding});
                  }
                  else
                  {
                     // If identity is accepted and we can decompress the content, do that
                     // Otherwise, 406
                     if (!is_accepted("identity") || !get_decompressor(encoding).has_value())
                     {
                        return make406("Requested encoding not supported.");
                     }

                     // Decompress the content (don't bother if it's a HEAD request)
                     if (request.method != "HEAD")
                     {
                        reply.body = getUncompressedContent(reply.body, encoding);
                     }
                  }
               }
            }
            else  // Request does not specify accepted encodings
            {
               if (content->contentEncoding)
               {
                  reply.headers.push_back({"Content-Encoding", *content->contentEncoding});
               }
            }

            return reply;
         }
      }

      if (account == Sites::service)
      {
         return serveSitesApp(request);
      }

      return std::nullopt;
   }

   void Sites::storeSys(std::string                path,
                        std::string                contentType,
                        std::optional<std::string> contentEncoding,
                        std::vector<char>          content)
   {
      Tables tables{};

      Checksum256 contentHash = sha256(content.data(), content.size());

      if (!linkImpl(tables, std::move(path), std::move(contentType), std::move(contentEncoding),
                    contentHash))
      {
         tables.open<SitesDataTable>().put({
             .hash = contentHash,
             .data = std::move(content),
         });
      }
   }

   void Sites::hardlink(std::string                path,
                        std::string                contentType,
                        std::optional<std::string> contentEncoding,
                        psibase::Checksum256       contentHash)
   {
      Tables tables{};

      if (!linkImpl(tables, std::move(path), std::move(contentType), std::move(contentEncoding),
                    contentHash))
      {
         abortMessage("Content must exist to use hardlink");
      }
   }

   void Sites::remove(std::string path)
   {
      Tables tables{};
      auto   table = tables.open<SitesContentTable>();
      if (auto existing = table.get(SitesContentKey{getSender(), path}))
      {
         table.remove(*existing);

         auto refsTable = tables.open<SitesDataRefTable>();
         decRef(tables, refsTable, existing->contentHash);
         fileChanged(existing->account, existing->path, Checksum256{});
      }
   }

   bool Sites::isValidPath(AccountNumber site, std::string path)
   {
      auto target  = normalizeTarget(path);
      auto content = getContentRow(site, target);
      return !!content;
   }

   std::optional<std::uint32_t> Sites::getSize(Checksum256 contentHash)
   {
      auto row = Tables{Sites::service, KvMode::read}.open<SitesDataTable>().get(contentHash);
      if (!row)
         return std::nullopt;
      return static_cast<std::uint32_t>(row->data.size());
   }

   std::optional<SitesContentRow> Sites::getProps(AccountNumber site, std::string path)
   {
      auto target = normalizeTarget(path);
      return getContentRow(site, target);
   }

   std::vector<char> Sites::getData(AccountNumber site, std::string path, bool decompress)
   {
      auto content = getContentRow(site, path);
      check(!!content, "Content not found");

      if (!content->contentEncoding || !decompress)
      {
         return getRawData(*content);
      }

      return getUncompressedContent(getRawData(*content), *content->contentEncoding);
   }

   void Sites::enableSpa(bool enable)
   {
      auto table = Tables{}.open<SiteConfigTable>();
      auto row   = table.get(getSender())
                     .value_or(SiteConfigRow{
                         .account = getSender(),
                         .spa     = enable,
                     });
      row.spa = enable;
      table.put(row);
   }

   void Sites::setCsp(std::string path, std::string csp)
   {
      Tables tables{};

      if (path == "*")
      {
         auto siteTable = tables.open<SiteConfigTable>();
         auto site = siteTable.get(getSender()).value_or(SiteConfigRow{.account = getSender()});
         site.globalCsp = std::optional{std::move(csp)};
         siteTable.put(std::move(site));
      }
      else
      {
         auto contentTable = tables.open<SitesContentTable>();
         auto content      = contentTable.get(SitesContentKey{getSender(), path});
         check(!!content, "Invalid path");

         content->csp = std::optional{std::move(csp)};
         contentTable.put(*content);
      }
   }

   void Sites::deleteCsp(std::string path)
   {
      Tables tables{};

      if (path == "*")
      {
         auto siteTable = tables.open<SiteConfigTable>();
         auto site      = siteTable.get(getSender());
         check(!!site, "Site not found");
         site->globalCsp = std::nullopt;
         siteTable.put(*site);
      }
      else
      {
         auto contentTable = tables.open<SitesContentTable>();
         auto content      = contentTable.get(SitesContentKey{getSender(), path});
         check(!!content, "Invalid path");

         content->csp = std::nullopt;
         contentTable.put(*content);
      }
   }

   void Sites::enableCache(bool enable)
   {
      auto table = Tables{}.open<SiteConfigTable>();
      auto row   = table.get(getSender()).value_or(SiteConfigRow{.account = getSender()});
      row.cache  = enable;
      table.put(row);
   }

   void Sites::setProxy(psibase::AccountNumber proxy)
   {
      auto self = getSender();

      std::set<psibase::AccountNumber> visited{self};
      psibase::AccountNumber           current = proxy;

      auto table = open<SiteConfigTable>();
      while (true)
      {
         auto [_, inserted] = visited.insert(current);
         check(inserted, "Proxy chain would create a cycle");

         auto siteConfig = table.get(current);
         if (!siteConfig || !siteConfig->proxyAccount)
         {
            break;
         }

         current = *siteConfig->proxyAccount;
      }

      auto row         = table.get(self).value_or(SiteConfigRow{.account = self});
      row.proxyAccount = std::optional{std::move(proxy)};
      table.put(row);
   }

   void Sites::clearProxy()
   {
      auto table = Tables{}.open<SiteConfigTable>();
      auto row   = table.get(getSender());
      if (!row || !row->proxyAccount)
      {
         return;
      }
      row->proxyAccount = std::nullopt;
      table.put(*row);
   }

   namespace
   {
      struct SiteConfig
      {
         psibase::AccountNumber account;
         bool                   spa       = false;
         bool                   cache     = true;
         std::string            globalCsp = "";
         std::string            proxy     = "";
      };
      PSIO_REFLECT(SiteConfig, account, spa, cache, globalCsp, proxy)

      struct Query
      {
         AccountNumber service;

         auto getDefaultCsp() const -> std::string { return DEFAULT_CSP_HEADER; }

         /// Gets the site config for a given site
         auto getConfig(AccountNumber account) const -> std::optional<SiteConfig>
         {
            auto tables = Sites::Tables{service, KvMode::read};

            // Get the site config, or return a default
            auto record = tables.open<SiteConfigTable>().get(account).value_or(
                SiteConfigRow{.account = account});
            return SiteConfig{.account   = record.account,
                              .spa       = record.spa,
                              .cache     = record.cache,
                              .globalCsp = record.globalCsp.value_or(""),
                              .proxy     = record.proxyAccount ? record.proxyAccount->str() : ""};
         }

         /// Gets all file properties for a given site
         auto getContent(AccountNumber                         account,
                         psio::graphql::key_range<std::string> range,
                         psio::graphql::page_args              page) const
         {
            auto tables = Sites::Tables{service, KvMode::read};

            auto idx =
                tables.open<SitesContentTable>().getIndex<0>().subindex<std::string>(account);

            return psio::graphql::paginate(
                psio::graphql::transform(IndexView{std::move(idx)},
                                         [](psio::shared_pssz<SitesContentRow> packed)
                                         {
                                            auto row = packed.unpack();
                                            row.csp  = row.csp.value_or("");
                                            return row;
                                         }),
                range, page, allRows);
         }

         /// Gets the file properties for a given site and path
         auto getContentAt(AccountNumber account,
                           std::string   path) const -> std::optional<SitesContentRow>
         {
            auto row = SystemService::getContentRow(account, normalizeTarget(path));
            if (!row)
            {
               return std::nullopt;
            }
            SitesContentRow result = *row;
            result.csp             = result.csp.value_or("");
            return result;
         }
      };
      PSIO_REFLECT(Query,                                  //
                   attr(service, psio::graphql::hidden),   //
                   method(getConfig, account),             //
                   method(getContent, account, range, page),  //
                   method(getContentAt, account, path),  //
                   method(getDefaultCsp)                 //
      );
   }  // namespace

   namespace
   {
      struct PluginFile
      {
         AccountNumber site;
         std::string   path;
         PSIO_REFLECT(PluginFile, site, path)
      };
      struct PluginHashesRequest
      {
         std::vector<PluginFile> files;
         PSIO_REFLECT(PluginHashesRequest, files)
      };
      struct PluginHashesReply
      {
         /// One per file asked about, in order: the hash of what the site
         /// serves there, or nothing
         std::vector<std::optional<Checksum256>> hashes;
         PSIO_REFLECT(PluginHashesReply, hashes)
      };
      constexpr std::size_t maxPluginHashes = 256;

      // POST /plugin-hashes: the hash of each named plugin file, in one
      // request. It says about each file what a GET of it would say (its
      // ETag is the start of this hash), for files ending in ".wasm" only,
      // and lists nothing: a path must be named to be answered. The
      // supervisor asks it at start-up for the plugins it keeps copies of.
      std::optional<HttpReply> servePluginHashes(const HttpRequest& request)
      {
         if (request.method != "POST" || request.path() != "/plugin-hashes")
            return std::nullopt;
         auto asked = psio::from_ijson<PluginHashesRequest>(request.body);
         check(asked.files.size() <= maxPluginHashes, "too many files asked about");
         PluginHashesReply reply;
         reply.hashes.reserve(asked.files.size());
         for (const auto& file : asked.files)
         {
            std::optional<Checksum256> hash;
            // The path is a file's name as stored: with a '?' or '#' the
            // look-up below would cut it short and answer for another file.
            if (file.path.find_first_of("?#") == std::string::npos)
            {
               auto target = normalizeTarget(file.path);
               if (target.ends_with(".wasm"))
                  if (auto row = getContentRow(file.site, target))
                     hash = row->contentHash;
            }
            reply.hashes.push_back(hash);
         }
         auto json = psio::to_ijson(reply);
         return HttpReply{
             .contentType = "application/json",
             .body        = {json.begin(), json.end()},
             .headers     = allowCors(),
         };
      }
   }  // namespace

   std::optional<HttpReply> Sites::serveSitesApp(const HttpRequest& request)
   {
      if (auto result = servePluginHashes(request))
         return result;

      if (auto result = psibase::serveGraphQL(request, Query{getReceiver()}))
         return result;

      if (auto result = psibase::serveSimpleUI<Sites, false>(request))
         return result;

      return std::nullopt;
   }
}  // namespace SystemService

PSIBASE_DISPATCH(SystemService::Sites)
