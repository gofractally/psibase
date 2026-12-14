#pragma once

#include <psibase/RpcFwd.hpp>
#include <psibase/block.hpp>
#include <psio/nested.hpp>
#include <string>
#include <vector>

namespace psibase
{
   // TODO: add this to web-services.md. Add note about proxy limiting who can set headers.
   struct HttpHeader
   {
      std::string name;
      std::string value;
      PSIO_REFLECT(HttpHeader, definitionWillNotChange(), attr(name, utf8), value)

      bool matches(std::string_view h) const;

      static std::optional<std::string_view> get(const std::vector<HttpHeader>&,
                                                 std::string_view name);
      static std::vector<std::string_view>   split(const std::vector<HttpHeader>&,
                                                   std::string_view name);
      static void remove(std::vector<HttpHeader>&, std::string_view name);

      static std::vector<std::string_view> getCookie(const std::vector<HttpHeader>&,
                                                     std::string_view name);
      static void removeCookies(std::vector<HttpHeader>&,
                                const std::function<bool(std::string_view)>& cond);
   };
   using HttpHeaders = std::vector<HttpHeader>;

   namespace detail
   {
      std::pair<std::string, std::string> readQueryItem(std::string_view&);

      std::string targetPath(std::string_view target);

      template <typename T>
      T targetQuery(std::string_view target)
      {
         T    result{};
         auto pos = target.find('?');
         if (pos != std::string::npos)
         {
            auto query = target.substr(pos + 1);
            while (!query.empty())
            {
               auto [key, value] = readQueryItem(query);
               psio::reflect<T>::visit_field_by_name(
                   result, std::string_view{key}, [&](auto& member) { member = std::move(value); });
            }
         }
         return result;
      }
   }  // namespace detail

   /// An HTTP Request
   ///
   /// Most services receive this via their `serveSys` action.
   /// [SystemService::HttpServer] receives it via its `serve` exported function.
   template <typename Body>
   struct BasicHttpRequest
   {
      std::string             host;         ///< Fully-qualified domain name
      std::string             method;       ///< "GET", "POST", "OPTIONS", "HEAD"
      std::string             target;       ///< Absolute path, e.g. "/index.js"
      std::string             contentType;  ///< "application/json", "text/html", ...
      std::vector<HttpHeader> headers;      ///< HTTP Headers
      Body                    body;         ///< Request body, e.g. POST data
      PSIO_REFLECT(BasicHttpRequest,
                   attr(host, utf8),
                   attr(method, utf8),
                   target,
                   attr(contentType, utf8),
                   headers,
                   body)

      /// Parses the query component
      ///
      /// T must be a reflected type, whose fields are assignable from
      /// a temporary string. The names of the fields are the query keys.
      /// The query should have the form `key1=value1&key2=value2...`
      ///
      /// The values will have %XX escapes decoded.
      template <typename T>
      T query() const
      {
         return detail::targetQuery<T>(target);
      }

      /// Returns the path component
      ///
      // %XX escapes are decoded.
      std::string path() const { return detail::targetPath(target); }

      /// Searches for a cookie by name
      ///
      /// The values returned are not validated or decoded
      std::vector<std::string_view> getCookie(std::string_view name) const
      {
         return HttpHeader::getCookie(headers, name);
      }

      /// Searches for a header by name (case-insensitive)
      ///
      /// The value returned is not validated or decoded
      std::optional<std::string_view> getHeader(std::string_view name) const
      {
         return HttpHeader::get(headers, name);
      }

      /// Searches for all instances of a header by name and splits at commas
      std::vector<std::string_view> getHeaderValues(std::string_view name) const
      {
         return HttpHeader::split(headers, name);
      }

      /// Removes all cookies whose names match a condition
      void removeCookies(const std::function<bool(std::string_view)>& cond)
      {
         return HttpHeader::removeCookies(headers, cond);
      }

      /// Removes a cookie
      void removeCookie(std::string_view name)
      {
         return HttpHeader::removeCookies(headers,
                                          [name](std::string_view key) { return key == name; });
      }

      /// Removes a header
      void removeHeader(std::string_view name) { return HttpHeader::remove(headers, name); }
   };

   /// Checks if the host indicates a development chain
   /// by looking for "localhost" in the host header
   bool isLocalhost(const HttpRequest& request);

   /// Return the root host for the request.
   /// - isSubdomain: indicates whether the host of the request is a
   ///   subdomain. If the host is not a subdomain, then the host
   ///   is the root host.
   ///
   /// Note: In most services, isSubdomain will be true, because
   /// the subdomain is used to dispatch serveSys. However, there
   /// are a few places that handle requests for any domain. These
   /// should typically use to<HttpServer>().rootHost (or XHttp for
   /// local services).
   std::string_view rootHost(const HttpRequest& request, bool isSubdomain = true);

   struct SplitURL
   {
      std::string_view scheme;
      std::string_view host;
      std::string_view path;

      std::string_view domain() const;
   };
   SplitURL splitURL(std::string_view url);

   struct URIPath
   {
      std::string path;
   };

   enum class HttpStatus : std::uint16_t
   {
      continue_                   = 100,
      switchingProtocols          = 101,
      ok                          = 200,
      created                     = 201,
      accepted                    = 202,
      nonAuthoritativeInformation = 203,
      noContent                   = 204,
      resetContent                = 205,
      partialContent              = 206,
      multipleChoices             = 300,
      movedPermanently            = 301,
      found                       = 302,
      seeOther                    = 303,
      notModified                 = 304,
      temporaryRedirect           = 307,
      permanentRedirect           = 308,
      badRequest                  = 400,
      unauthorized                = 401,
      forbidden                   = 403,
      notFound                    = 404,
      methodNotAllowed            = 405,
      notAcceptable               = 406,
      proxyAuthenticationRequired = 407,
      requestTimeout              = 408,
      conflict                    = 409,
      gone                        = 410,
      lengthRequired              = 411,
      preconditionFailed          = 412,
      contentTooLarge             = 413,
      uriTooLong                  = 414,
      unsupportedMediaType        = 415,
      rangeNotSatisfiable         = 416,
      expectationFailed           = 417,
      misdirectedRequest          = 421,
      unprocessableContent        = 422,
      upgradeRequired             = 426,
      tooManyRequests             = 429,
      internalServerError         = 500,
      notImplemented              = 501,
      badGateway                  = 502,
      serviceUnavailable          = 503,
      gatewayTimeout              = 504,
      httpVersionNotSupported     = 505
   };

   /// An HTTP reply
   ///
   /// Services return this from their `serveSys` action.
   template <typename T>
   struct BasicHttpReply
   {
      HttpStatus              status = HttpStatus::ok;
      std::string             contentType;  ///< "application/json", "text/html", ...
      T                       body;         ///< Response body
      std::vector<HttpHeader> headers;      ///< HTTP Headers

      /// Searches for a header by name (case-insensitive)
      ///
      /// The value returned is not validated or decoded
      std::optional<std::string_view> getHeader(std::string_view name) const
      {
         return HttpHeader::get(headers, name);
      }

      /// Searches for all instances of a header by name and splits at commas
      std::vector<std::string_view> getHeaderValues(std::string_view name) const
      {
         return HttpHeader::split(headers, name);
      }

      static BasicHttpReply methodNotAllowed(const HttpRequest& req);

      PSIO_REFLECT(BasicHttpReply, status, attr(contentType, utf8), body, headers)
   };

   std::vector<HttpHeader> allowCors(std::string_view origin = "*");
   std::vector<HttpHeader> allowCors(const HttpRequest& req,
                                     AccountNumber      account,
                                     bool               hostIsSubdomain = true);
   std::vector<HttpHeader> allowCors(const HttpRequest&                req,
                                     const std::vector<AccountNumber>& accounts,
                                     bool                              hostIsSubdomain = true);
   std::vector<HttpHeader> allowCorsSubdomains(const HttpRequest& req, bool hostIsSubdomain = true);

   using HttpReply = BasicHttpReply<std::vector<char>>;

   using HttpReplyRef = BasicHttpReply<std::span<const char>>;

   /// One stretch of a file in the node's file store.
   struct HttpFileStretch
   {
      std::string   file;
      std::uint64_t offset = 0;
      std::uint64_t length = 0;
      PSIO_REFLECT(HttpFileStretch, attr(file, utf8), offset, length)
   };

   /// A reply whose body is stretches of files in the node's file store,
   /// one after the other.
   ///
   /// A node-local service does not build such a body: it answers with a
   /// reply that has no body and the header `sendFileHeader`, whose value is
   /// a list of stretches separated by commas, each "<name>;<offset>;<length>":
   ///
   ///     X-Psibase-Send-File: <name>;<offset>;<length>,<name>;<offset>;<length>
   ///
   /// One stretch is a list of one; there are at most `maxFileStretches`. A
   /// name holds no comma, no semicolon and no control character, and the
   /// HTTP service refuses a header that is not exactly of this form: an
   /// empty list, an empty item, an item of other than three fields, a
   /// number that is not decimal digits, a stretch too many. Nothing is cut
   /// down to fit. The HTTP service takes the header off (it never reaches
   /// a client) and hands the node this record; the node checks every
   /// stretch against the service's own files before it sends a byte, then
   /// sends the reply's headers, with the sum as Content-Length, and the
   /// bytes of the stretches in order, as fast as the client takes them. A
   /// stretch of no bytes is allowed. The reply's other headers pass as
   /// they are. Used with socketSend and `sendFilesFlag`.
   struct HttpFilesReply
   {
      HttpReply                    reply;
      AccountNumber                service;
      std::vector<HttpFileStretch> stretches;
      PSIO_REFLECT(HttpFilesReply, reply, service, stretches)
   };
   inline constexpr std::string_view sendFileHeader   = "X-Psibase-Send-File";
   inline constexpr std::uint32_t    sendFilesFlag    = 2;
   inline constexpr std::size_t      maxFileStretches = 1024;

   /// The record of one stretch that the C++ node and the C++ tester still
   /// read (`sendFileFlag`). The HTTP service does not send it any more: a
   /// C++ node sends no file until it reads HttpFilesReply. It is not a
   /// second form kept beside the list: this record and `sendFileFlag` go
   /// when the C++ node reads HttpFilesReply.
   struct HttpFileReply
   {
      HttpReply     reply;
      AccountNumber service;
      std::string   file;
      std::uint64_t offset = 0;
      std::uint64_t length = 0;
      PSIO_REFLECT(HttpFileReply, reply, service, attr(file, utf8), offset, length)
   };
   inline constexpr std::uint32_t sendFileFlag = 1;

   /// One row of an HttpRows reply.
   struct HttpRow
   {
      /// The database the row is in, as the number of its DbId. A node
      /// sends rows of `service` and `writeOnly`.
      std::uint32_t db = 0;
      /// The whole key of the row in that database: a handle's prefix
      /// followed by the key passed with it.
      std::vector<char> key;
      PSIO_REFLECT(HttpRow, db, key)
   };

   /// A reply whose body is the values of rows, one after the other
   /// (gofractally/psibase#2431): a file kept as chunks.
   ///
   /// A query service does not build such a body. It answers with status
   /// 200, the content type and headers of the whole file, the header
   /// `sendRowsHeader` with the value `1`, and this record, packed, as the
   /// body. The node sends the headers and then the rows' values as fast as
   /// the client takes them, a row at a time. It answers `Range`,
   /// `If-Range`, `If-None-Match` (against the reply's `ETag`) and `HEAD`
   /// itself.
   ///
   /// The rows must be ones whose value never changes while the key exists
   /// (content named by its hash): the node reads each when it is about to
   /// send it, at the state published then.
   struct HttpRows
   {
      /// The bytes of the whole body.
      std::uint64_t size = 0;
      /// Every row but the last holds exactly this many bytes; the last
      /// holds the rest (at least one byte).
      std::uint64_t rowSize = 0;
      /// The rows, in order: `ceil(size / rowSize)` of them.
      std::vector<HttpRow> rows;
      PSIO_REFLECT(HttpRows, size, rowSize, rows)
   };
   inline constexpr std::string_view sendRowsHeader = "X-Psibase-Send-Rows";
}  // namespace psibase
