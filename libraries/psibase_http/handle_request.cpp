#include "http_session_base.hpp"
#include "websocket.hpp"
#include "websocket_delta_stream_session.hpp"
#include <psibase/deltaJoin.hpp>
#include "websocket_health_session.hpp"
#include "websocket_log_session.hpp"

#include <boost/asio/dispatch.hpp>
#include <boost/beast/version.hpp>
#include <boost/beast/websocket.hpp>
#include <boost/type_erasure/is_empty.hpp>
#include <charconv>
#include <cmath>
#include <fstream>
#include <psibase/BlockContext.hpp>
#include <psibase/FileStore.hpp>
#include <psibase/HealthSampler.hpp>
#include <rapidjson/document.h>
#include <sys/stat.h>
#include <psibase/UsageMeter.hpp>
#include <psibase/HttpHeaders.hpp>
#include <psibase/Rpc.hpp>
#include <psibase/Socket.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/WebSocket.hpp>
#include <psibase/finally.hpp>
#include <psibase/serviceEntry.hpp>
#include <psio/json.hpp>
#include <unordered_set>

namespace beast     = boost::beast;
namespace bhttp     = beast::http;
namespace websocket = beast::websocket;
using steady_clock  = std::chrono::steady_clock;

namespace psibase::http
{
   bool isWebsocketUpgrade(const http_session_base::request_type& req, const HttpReply& reply)
   {
      if (!websocket::is_upgrade(req))
         return false;
      if (!isWebSocketHandshake(reply))
         return false;
      HttpRequest request{
          .host = req[bhttp::field::host], .method = req.method_string(), .target = req.target()};

      // TODO: only copy the headers that are actually used
      for (auto iter = req.begin(); iter != req.end(); ++iter)
      {
         request.headers.emplace_back(
             HttpHeader{std::string(iter->name_string()), std::string(iter->value())});
      }

      return isWebSocketHandshake(request, reply);
   }

   // Private HTTP headers that are not forwarded to wasm
   const std::unordered_set<std::string> private_headers = {"proxy-authorization"};

   bool is_private_header(const std::string& name)
   {
      std::string lower_name = ToLower{}(name);
      return private_headers.find(lower_name) != private_headers.end();
   }

   template <typename T>
   constexpr std::size_t function_arg_count = 0;

   template <typename R, typename... T>
   constexpr std::size_t function_arg_count<std::function<R(T...)>> = sizeof...(T);

   beast::string_view remove_scheme(beast::string_view origin)
   {
      auto pos = origin.find("://");
      if (pos != beast::string_view::npos)
      {
         return origin.substr(pos + 3);
      }
      return origin;
   }

   std::pair<beast::string_view, beast::string_view> split_port(beast::string_view host)
   {
      if (auto pos = host.rfind(':'); pos != std::string::npos)
      {
         if (host.find(']', pos) == std::string::npos)
         {
            return {host.substr(0, pos), host.substr(pos)};
         }
      }
      return {host, {}};
   }

   beast::string_view deport(beast::string_view host)
   {
      if (auto pos = host.rfind(':'); pos != std::string::npos)
      {
         if (host.find(']', pos) == std::string::npos)
         {
            return host.substr(0, pos);
         }
      }
      return host;
   }

   std::pair<beast::string_view, beast::string_view> parse_uri(beast::string_view uri)
   {
      if (uri.starts_with("http://"))
      {
         uri = uri.substr(7);
      }
      else if (uri.starts_with("https://"))
      {
         uri = uri.substr(8);
      }
      else
      {
         return {};
      }
      auto pos         = uri.find('/');
      auto authority   = uri.substr(0, pos);
      auto path        = pos == std::string::npos ? "/" : uri.substr(pos);
      auto enduserinfo = authority.find('@');
      auto host = enduserinfo == std::string::npos ? authority : authority.substr(enduserinfo + 1);
      return {host, path};
   }

   // Returns the host and path for the request. See RFC 9112 § 3.2 and 3.3
   std::pair<beast::string_view, beast::string_view> parse_request_target(
       const http_session_base::request_type& request)
   {
      auto target = request.target();
      if (target.starts_with('/') || target == "*")
      {
         return {request[bhttp::field::host], target};
      }
      else
      {
         // We are not a proxy, so we don't need to support authority-form
         return parse_uri(target);
      }
   }

   std::vector<char> to_vector(std::string_view s)
   {
      return std::vector(s.begin(), s.end());
   }

   // The block an answer was read at (gofractally/psibase#2357). Every
   // reply a service sends leaves with these two headers, set here and
   // nowhere else: a service cannot set or alter them.
   constexpr std::string_view blockHeader   = "Psibase-Block";
   constexpr std::string_view blockIdHeader = "Psibase-Block-Id";

   // Whether a Cache-Control value lets a cache answer with this reply
   // later: `immutable`, `max-age` or `s-maxage`. Directive names are
   // case-insensitive and are separated by commas; a value follows `=`.
   bool isStoredReply(std::string_view cacheControl)
   {
      while (!cacheControl.empty())
      {
         auto end       = cacheControl.find(',');
         auto directive = cacheControl.substr(0, end);
         cacheControl =
             end == std::string_view::npos ? std::string_view{} : cacheControl.substr(end + 1);
         directive = directive.substr(0, directive.find('='));
         while (!directive.empty() && (directive.front() == ' ' || directive.front() == '\t'))
            directive.remove_prefix(1);
         while (!directive.empty() && (directive.back() == ' ' || directive.back() == '\t'))
            directive.remove_suffix(1);
         if (boost::beast::iequals(directive, "immutable") ||
             boost::beast::iequals(directive, "max-age") ||
             boost::beast::iequals(directive, "s-maxage"))
            return true;
      }
      return false;
   }

   // Says which block a service's reply was read at: `head`, the head of
   // the run that sent it. Whatever the service put under either name is
   // removed first. A reply that a cache will give out again (see
   // isStoredReply) and a 304, which stands for one, are not stamped:
   // the stamp would be read long after the block. Nor is a reply that no
   // run sent (`head` is null). The two names are added to what a page on
   // another origin may read, after whatever the service exposed.
   void stampBlock(auto& res, const BlockStamp* head)
   {
      // A service can put a stamp on no reply, cached or not: the names
      // are removed whether or not the node then sets them.
      res.erase(blockHeader);
      res.erase(blockIdHeader);
      if (!head || res.result() == bhttp::status::not_modified)
         return;
      for (auto [iter, end] = res.equal_range(bhttp::field::cache_control); iter != end; ++iter)
         if (isStoredReply(iter->value()))
            return;
      static constexpr char digits[] = "0123456789abcdef";
      std::string           id;
      id.reserve(head->blockId.size() * 2);
      for (unsigned char byte : head->blockId)
      {
         id.push_back(digits[byte >> 4]);
         id.push_back(digits[byte & 0xf]);
      }
      res.set(blockHeader, std::to_string(head->blockNum));
      res.set(blockIdHeader, id);

      std::string expose;
      bool        both = false;
      for (auto [iter, end] = res.equal_range(bhttp::field::access_control_expose_headers);
           iter != end; ++iter)
      {
         std::string_view value = iter->value();
         bool             num = false, hex = false;
         for (auto rest = value; !rest.empty();)
         {
            auto comma = rest.find(',');
            auto name  = rest.substr(0, comma);
            rest = comma == std::string_view::npos ? std::string_view{} : rest.substr(comma + 1);
            while (!name.empty() && (name.front() == ' ' || name.front() == '\t'))
               name.remove_prefix(1);
            while (!name.empty() && (name.back() == ' ' || name.back() == '\t'))
               name.remove_suffix(1);
            num = num || boost::beast::iequals(name, blockHeader);
            hex = hex || boost::beast::iequals(name, blockIdHeader);
         }
         both = both || (num && hex);
         if (!value.empty())
         {
            if (!expose.empty())
               expose += ", ";
            expose += value;
         }
      }
      if (!both)
      {
         if (!expose.empty())
            expose += ", ";
         expose += blockHeader;
         expose += ", ";
         expose += blockIdHeader;
      }
      res.set(bhttp::field::access_control_expose_headers, expose);
   }

   struct QueryTimes
   {
      std::chrono::microseconds             packTime;
      std::chrono::microseconds             serviceLoadTime;
      std::chrono::microseconds             databaseTime;
      std::chrono::microseconds             wasmExecTime;
      std::chrono::steady_clock::time_point startTime;
   };

   struct HttpReplyBuilder
   {
      const http_config& config;
      unsigned           req_version;
      bool               req_keep_alive;
      // Whether replies tell the browser to use https for this host from
      // now on: the connection is TLS and the host is not a localhost name.
      // (The rule ignores ports, so on localhost it would break every other
      // plain-http development server under the same name.)
      bool strict_transport = false;
      // Set when the request comes from a page on another host of this
      // network (same parent domain). Such a page asks the browser to send
      // the visitor's cookie so the request can be billed, and a browser
      // only lets it read the reply if the reply names that page's origin
      // rather than "any origin". See fixSiblingCors.
      std::string sibling_origin;
      std::string requested_headers;

      HttpReplyBuilder(server_state&                          server,
                       const http_session_base::request_type& req,
                       bool                                   secure = false)
          : config(*server.http_config),
            req_version(req.version()),
            req_keep_alive(req.keep_alive())
      {
         if (secure)
         {
            std::string_view host = req[bhttp::field::host];
            host                  = host.substr(0, host.find(':'));
            strict_transport = host != "localhost" && !host.ends_with(".localhost");
         }
         std::string_view origin = req[bhttp::field::origin];
         if (auto pos = origin.find("://"); pos != std::string_view::npos)
         {
            auto from = origin.substr(pos + 3);
            from      = from.substr(0, from.find(':'));
            std::string_view to = req[bhttp::field::host];
            to                  = to.substr(0, to.find(':'));
            auto parent = [](std::string_view h)
            {
               auto dot = h.find('.');
               return dot == std::string_view::npos ? std::string_view{} : h.substr(dot + 1);
            };
            // Node-local x- services answer for themselves and are left alone.
            if (from != to && !parent(from).empty() && parent(from) == parent(to) &&
                !to.starts_with("x-"))
            {
               sibling_origin    = std::string(origin);
               requested_headers = std::string(req[bhttp::field::access_control_request_headers]);
            }
         }
      }

      // Turns "any origin may read this" into "this sibling page may read
      // this, with the visitor's cookie attached". The app that produced
      // the reply was told nothing about the user for such a request (the
      // chain's HTTP service withholds it), so the reply is what an
      // anonymous caller would get and is as public as before.
      void fixSiblingCors(auto& res) const
      {
         if (sibling_origin.empty())
            return;
         auto allow = res.find(bhttp::field::access_control_allow_origin);
         // Either "anyone", or this very page named by the service itself.
         if (allow == res.end() || (allow->value() != "*" && allow->value() != sibling_origin))
            return;
         res.set(bhttp::field::access_control_allow_origin, sibling_origin);
         res.set(bhttp::field::access_control_allow_credentials, "true");
         res.insert(bhttp::field::vary, "Origin");
         // With credentials a browser reads "*" in these as a literal name.
         if (auto h = res.find(bhttp::field::access_control_allow_headers);
             h != res.end() && h->value().find('*') != std::string_view::npos &&
             !requested_headers.empty())
            res.set(bhttp::field::access_control_allow_headers, requested_headers);
      }

      // The node's own answer to a run of `serve` that failed, made
      // readable by the sibling page that asked (as fixSiblingCors makes a
      // service's answer): the service did not get to say who may read its
      // answer, and without this a browser gives the page no status and no
      // body, only its own error. Nobody else is named: no wildcard. (The
      // Rust node's failure_for_sibling.)
      void failureForSibling(auto& res) const
      {
         if (sibling_origin.empty())
            return;
         res.set(bhttp::field::access_control_allow_origin, sibling_origin);
         res.set(bhttp::field::access_control_allow_credentials, "true");
         res.insert(bhttp::field::vary, "Origin");
      }

      void setCors(auto& res, bool allow_cors) const
      {
         if (allow_cors)
         {
            res.set(bhttp::field::access_control_allow_origin, "*");
            res.set(bhttp::field::access_control_allow_methods, "POST, GET, OPTIONS, HEAD");
            res.set(bhttp::field::access_control_allow_headers, "*");
         }
      }

      void setKeepAlive(auto& res) const
      {
         if (strict_transport)
            res.set(bhttp::field::strict_transport_security,
                    "max-age=31536000; includeSubDomains");
         bool keep_alive = req_keep_alive && !config.status.load().shutdown;
         res.keep_alive(keep_alive);
         if (keep_alive)
         {
            if (auto usec = config.idle_timeout_us.load(); usec >= 0)
            {
               auto sec =
                   std::chrono::duration_cast<std::chrono::seconds>(std::chrono::microseconds{usec})
                       .count();
               res.set(bhttp::field::keep_alive, "timeout=" + std::to_string(sec));
            }
         }
      }

      // Returns a method_not_allowed response
      auto methodNotAllowed(beast::string_view target,
                            beast::string_view method,
                            beast::string_view allowed_methods,
                            bool               allow_cors = false) const
      {
         bhttp::response<bhttp::vector_body<char>> res{bhttp::status::method_not_allowed,
                                                       req_version};
         res.set(bhttp::field::server, BOOST_BEAST_VERSION_STRING);
         res.set(bhttp::field::content_type, "text/html");
         res.set(bhttp::field::allow, allowed_methods);
         setCors(res, allow_cors);
         setKeepAlive(res);
         res.body() = to_vector("The resource '" + std::string(target) +
                                "' does not accept the method " + std::string(method) + ".");
         res.prepare_payload();
         return res;
      }

      // Returns an error response
      auto error(bhttp::status      status,
                 beast::string_view why,
                 bool               allow_cors   = false,
                 const char*        content_type = "text/html") const
      {
         bhttp::response<bhttp::vector_body<char>> res{status, req_version};
         res.set(bhttp::field::server, BOOST_BEAST_VERSION_STRING);
         res.set(bhttp::field::content_type, content_type);
         setCors(res, allow_cors);
         setKeepAlive(res);
         res.body() = std::vector(why.begin(), why.end());
         res.prepare_payload();
         return res;
      }

      auto notFound(beast::string_view target, bool allow_cors = false) const
      {
         return error(bhttp::status::not_found,
                      "The resource '" + std::string(target) + "' was not found.", allow_cors);
      }
      auto badRequest(beast::string_view why) const
      {
         return error(bhttp::status::bad_request, why);
      };

      // Returns an error response with a WWW-Authenticate header
      auto authError(bhttp::status status, std::string&& www_auth) const
      {
         bhttp::response<bhttp::vector_body<char>> res{status, req_version};
         res.set(bhttp::field::server, BOOST_BEAST_VERSION_STRING);
         res.set(bhttp::field::content_type, "text/html");
         res.set(bhttp::field::www_authenticate, std::move(www_auth));
         setKeepAlive(res);
         res.body() = to_vector("Not authorized");
         res.prepare_payload();
         return res;
      }

      auto ok(std::vector<char>              reply,
              const char*                    content_type,
              const std::vector<HttpHeader>* headers    = nullptr,
              bool                           allow_cors = false) const
      {
         bhttp::response<bhttp::vector_body<char>> res{bhttp::status::ok, req_version};
         res.set(bhttp::field::server, BOOST_BEAST_VERSION_STRING);
         if (headers)
            for (auto& h : *headers)
               res.set(h.name, h.value);
         res.set(bhttp::field::content_type, content_type);
         setCors(res, allow_cors);
         setKeepAlive(res);
         res.body() = std::move(reply);
         res.prepare_payload();
         return res;
      }

      auto okNoContent(bool allow_cors = false) const
      {
         bhttp::response<bhttp::vector_body<char>> res{bhttp::status::ok, req_version};
         res.set(bhttp::field::server, BOOST_BEAST_VERSION_STRING);
         setCors(res, allow_cors);
         setKeepAlive(res);
         res.prepare_payload();
         return res;
      }

      auto accepted() const
      {
         bhttp::response<bhttp::vector_body<char>> res{bhttp::status::accepted, req_version};
         res.set(bhttp::field::server, BOOST_BEAST_VERSION_STRING);
         setKeepAlive(res);
         res.prepare_payload();
         return res;
      }
   };

   template <typename F, typename E>
   struct HttpSocket : AutoCloseSocket, std::enable_shared_from_this<HttpSocket<F, E>>
   {
      explicit HttpSocket(http_session_base::request_type&&    req,
                          std::shared_ptr<http_session_base>&& session,
                          F&&                                  f,
                          E&&                                  err)
          : req(std::move(req)),
            session(std::move(session)),
            callback(std::forward<F>(f)),
            err(std::forward<E>(err))
      {
      }
      // `refusal`: the message is the node's answer to a run of `serve`
      // that failed, JSON
      void autoCloseImpl(std::string message, bool refusal = false)
      {
         sendImpl([message = std::move(message), refusal](HttpSocket* self) mutable
                  { return self->err(message, refusal); });
      }
      void autoReply(std::optional<std::string>&& message,
                     std::optional<std::string>&& refusal = {}) noexcept
      {
         // A run of `serve` that failed: who failed it and with what
         // (doc/consensus/host-api.md, section 16). Not a write of the
         // host configuration that the node refused by rule: that one is
         // answered with the reason, 403 (the `err` of handle_request).
         if (message && refusal && !message->starts_with(hostConfigRefused))
            return autoCloseImpl(std::move(*refusal), true);
         if (!message && parse_request_target(req).second.starts_with("/native/"))
         {
            try
            {
               handleNativeRequest();
               if (session && session->can_read())
                  session->do_read();
            }
            catch (std::exception& e)
            {
               autoCloseImpl("exception: " + std::string(e.what()));
            }
            catch (...)
            {
               autoCloseImpl("query failed: unknown exception\n");
            }
         }
         else
         {
            autoCloseImpl(std::move(message).value_or("service did not send a response"));
         }
      }
      void onClose(const std::optional<std::string>& message) noexcept override
      {
         closeWith(message, {});
      }
      // The refusal answers the request whose own run of `serve` failed.
      // A request that an earlier run left with a service, and that this
      // run only owned, is closed with the words as before.
      void onServeFailed(const std::optional<std::string>& message,
                         const std::string&                refusal) noexcept override
      {
         closeWith(message, inServe.load() ? std::optional{refusal} : std::nullopt);
      }
      void closeWith(const std::optional<std::string>& message,
                     std::optional<std::string>        refusal) noexcept
      {
         session->post(
             [self = this->shared_from_this(), message = message,
              refusal = std::move(refusal)]() mutable
             {
                callClose(self->session->server, self->session->logger, *self);
                if (!self->replySent.exchange(true))
                {
                   self->autoReply(std::move(message), std::move(refusal));
                }
             });
      }
      void onLock(CloseLock&&) override { assert(!"Incoming HttpSocket should not call onLock"); }
      // The node's own answer to a request it ends itself: 503 and JSON
      // (gofractally/psibase#2419, PUSH-LEVELS.md "Outcomes from the
      // node"). No state was read for it. On the session's strand.
      void nodeAnswer(std::string_view json)
      {
         if (replySent.exchange(true))
            return;
         HttpReply result{.status      = HttpStatus::serviceUnavailable,
                          .contentType = "application/json",
                          .body        = std::vector<char>(json.begin(), json.end())};
         sendImpl([result = std::move(result)](HttpSocket* self) mutable
                  { return self->callback(std::move(result), nullptr); });
      }
      // What the request was answered from the callback of a block that
      // did not become this node's head
      void sendLost(Writer&) override
      {
         session->post(
             [self = this->shared_from_this()]
             {
                self->nodeAnswer(
                    R"({"outcome":"lost","error":"the block this was answered from did not become this node's head; nothing is confirmed. Push the same transaction again to learn what became of it."})");
             });
      }
      // The call of the service returned and the request has no answer:
      // a service holds it. If the server stops before the service
      // answers, the node does.
      void heldByService()
      {
         session->post(
             [self = this->shared_from_this()]
             {
                if (self->replySent.load())
                   return;
                auto end = [weak = std::weak_ptr{self}]
                {
                   if (auto self = weak.lock())
                      self->nodeAnswer(
                          R"({"outcome":"wait_ended","error":"the node is stopping and ends this request with its outcome unknown; what it waited for may still happen. Ask again, or push the same transaction again, to learn what became of it."})");
                };
                if (self->session->stopping())
                   end();
                else
                   self->session->end_held_request = std::move(end);
             });
      }
      // A reply whose body is part of a file in the node's file store
      // (HttpFileReply in Rpc.hpp). The headers come from the service; the
      // bytes go from the file to the connection without passing through a
      // service, a piece at a time.
      void sendFile(std::span<const char> data, const std::optional<BlockStamp>& head)
      {
         if (replySent.exchange(true))
            return;
         auto file = psio::from_pssz<HttpFileReply>(data);
         auto self = this->shared_from_this();
         auto fail = [&](HttpStatus status, std::string_view message)
         {
            HttpReply result{.status      = status,
                             .contentType = "text/plain",
                             .body        = std::vector<char>(message.begin(), message.end())};
            session->post(
                [self, result = std::move(result)]() mutable
                {
                   // The node's own words: no state was read for them
                   self->sendImpl([result = std::move(result)](HttpSocket* self) mutable
                                  { return self->callback(std::move(result), nullptr); });
                });
         };
         auto code = static_cast<std::uint16_t>(file.reply.status);
         if (code < 200 || code > 599)
            return fail(HttpStatus::internalServerError, "Invalid status code");
         auto store = session->server.sharedState->files();
         int  fd    = store ? store->open(file.service, file.file) : -1;
         if (fd < 0)
            return fail(HttpStatus::notFound, "The file is not on this node");
         auto body = std::make_shared<range_file_body::value_type>(fd, file.offset, file.length);
         struct stat st;
         if (::fstat(fd, &st) < 0 || file.offset > static_cast<std::uint64_t>(st.st_size) ||
             file.length > static_cast<std::uint64_t>(st.st_size) - file.offset)
            return fail(HttpStatus::internalServerError, "The file is shorter than expected");

         auto res = std::make_shared<http_session_base::file_message_type>(
             bhttp::int_to_status(code), req.version());
         res->set(bhttp::field::server, BOOST_BEAST_VERSION_STRING);
         for (auto& h : file.reply.headers)
         {
            if (boost::beast::iequals(h.name, "set-cookie"))
               res->insert(h.name, h.value);
            else
               res->set(h.name, h.value);
         }
         if (!file.reply.contentType.empty())
            res->set(bhttp::field::content_type, file.reply.contentType);
         stampBlock(*res, head ? &*head : nullptr);
         res->keep_alive(req.keep_alive());
         res->body() = std::move(*body);
         res->content_length(file.length);
         session->post([self, res]() mutable
                       {
                          self->sendImpl([res](HttpSocket*) mutable { return std::move(*res); });
                       });
      }
      void send(Writer& writer, std::span<const char> data, std::uint32_t flags) override
      {
         sendAt(writer, data, flags, nullptr);
      }
      // The reply of a service. It is stamped with the head of the run
      // that is sending it, which is a later run than the one the request
      // arrived in if the reply was deferred (gofractally/psibase#2357).
      void sendAt(Writer&               writer,
                  std::span<const char> data,
                  std::uint32_t         flags,
                  const HeadBlock*      headOfRun) override
      {
         if (flags != sendFileFlag && flags != 0)
            abortMessage("Invalid flags for HttpSocket: " + std::to_string(flags));
         // Looked up now, in the run: the reply is written on another thread
         std::optional<BlockStamp> head;
         if (headOfRun && !replySent.load())
            head = (*headOfRun)();
         if (flags == sendFileFlag)
            return sendFile(data, head);
         if (replySent.exchange(true))
            return;
         auto result = psio::from_pssz<HttpReply>(data);
         if (result.status == HttpStatus::switchingProtocols)
         {
            if (isWebsocketUpgrade(req, result))
            {
               acceptWebSocket(writer, std::move(result));
            }
            else
            {
               autoCloseImpl("Invalid protocol upgrade");
               throw std::runtime_error("Invalid protocol upgrade");
            }
         }
         else if (static_cast<std::uint16_t>(result.status) < 200 ||
                  static_cast<std::uint16_t>(result.status) > 599)
         {
            autoCloseImpl("Invalid status code");
            throw std::runtime_error("Invalid status code");
         }
         else
         {
            // A body that is rows of the state (gofractally/psibase#2431)
            std::optional<RowsPlan> plan;
            try
            {
               auto header = [&](bhttp::field name) -> std::optional<std::string_view>
               {
                  if (auto pos = req.find(name); pos != req.end())
                     return std::string_view{pos->value()};
                  return std::nullopt;
               };
               plan = planRows({.method      = std::string_view{req.method_string()},
                                .range       = header(bhttp::field::range),
                                .ifRange     = header(bhttp::field::if_range),
                                .ifNoneMatch = header(bhttp::field::if_none_match)},
                               result);
               if (plan)
                  return sendRows(std::move(result), std::move(*plan), head);
            }
            catch (std::exception& e)
            {
               PSIBASE_LOG(session->logger, warning) << e.what();
               std::string_view message = e.what();
               result = HttpReply{.status      = HttpStatus::internalServerError,
                                  .contentType = "text/plain",
                                  .body = std::vector<char>(message.begin(), message.end())};
               // The node's own words: no state was read for them
               head.reset();
            }
            auto self = this->shared_from_this();
            session->post(
                [self = std::move(self), result = std::move(result), head]() mutable
                {
                   self->sendImpl(
                       [result = std::move(result), head](HttpSocket* self) mutable
                       { return self->callback(std::move(result), head ? &*head : nullptr); });
                });
         }
      }
      // The reply of a service whose body the node sends from rows
      // (rows_reply.hpp). The first row that will be sent is read here, so
      // that a row that is not there is a 500 and not a reply that stops.
      // Throws what the 500 says.
      void sendRows(HttpReply&& result, RowsPlan&& plan, const std::optional<BlockStamp>& head)
      {
         auto state = session->server.sharedState;
         rows_body::value_type body;
         body.length = plan.length;
         body.parts  = std::move(plan.parts);
         body.read   = [state](DbId db, std::span<const char> key)
         { return state->readRow(db, key); };
         body.fault = [logger = session->logger](const std::string& why) mutable
         { PSIBASE_LOG(logger, error) << "FAULT: a reply was cut short: " << why; };
         if (!body.parts.empty())
         {
            const auto& part  = body.parts.front();
            auto        value = body.read(part.db, part.key);
            std::string why;
            if (!value)
               why = rowMissing(part);
            else if (value->size() != part.rowLen)
               why = rowWrongLength(part, value->size());
            if (!why.empty())
            {
               PSIBASE_LOG(session->logger, error) << "FAULT: " << why;
               throw std::runtime_error(why);
            }
            body.first = std::move(*value);
         }
         // The headers as for any reply of a service, then what the plan
         // sets. (The reply has no body now.)
         auto plain = callback(std::move(result), head ? &*head : nullptr);
         auto res   = std::make_shared<http_session_base::rows_message_type>(
             std::move(plain.base()));
         res->result(plan.status);
         for (const auto& [name, value] : plan.set)
            res->set(name, value);
         // A reply that lets scripts of other origins read some of its
         // headers lets them read the ones set here too: a reader of
         // ranges needs Content-Range.
         if (!plan.set.empty())
            if (auto exposed = res->find(bhttp::field::access_control_expose_headers);
                exposed != res->end())
               res->set(bhttp::field::access_control_expose_headers,
                        exposeRowsHeaders(exposed->value(), plan.set));
         res->body() = std::move(body);
         res->content_length(plan.length);
         session->post(
             [self = this->shared_from_this(), res]() mutable
             { self->sendImpl([res](HttpSocket*) mutable { return std::move(*res); }); });
      }
      void sendImpl(auto&& make_reply)
      {
         if (!session)
            return;
         session->end_held_request = nullptr;
         session->pause_read = false;
         {
            auto  endTime = steady_clock::now();
            auto& logger  = session->logger;
            BOOST_LOG_SCOPED_LOGGER_TAG(logger, "Trace", std::move(trace));

            // TODO: consider bundling into a single attribute
            BOOST_LOG_SCOPED_LOGGER_TAG(logger, "PackTime", queryTimes.packTime);
            BOOST_LOG_SCOPED_LOGGER_TAG(logger, "ServiceLoadTime", queryTimes.serviceLoadTime);
            BOOST_LOG_SCOPED_LOGGER_TAG(logger, "DatabaseTime", queryTimes.databaseTime);
            BOOST_LOG_SCOPED_LOGGER_TAG(logger, "WasmExecTime", queryTimes.wasmExecTime);
            BOOST_LOG_SCOPED_LOGGER_TAG(logger, "ResponseTime",
                                        std::chrono::duration_cast<std::chrono::microseconds>(
                                            endTime - queryTimes.startTime));
            // Usage metering: the reply belongs to this request's identity,
            // whatever the connection is doing by now.
            session->reply_usage = this->usage();
            (*session)(make_reply(this));
         }
         if (session->can_read())
            session->do_read();
      }
      void acceptWebSocket(Writer& writer, HttpReply&& result)
      {
         auto self      = this->shared_from_this();
         auto newSocket = std::make_shared<WebSocket>(session->server, this->info());
         auto cl        = session->server.sharedState->sockets()->lockClose(self);
         if (!cl)
            return;
         AutoCloseSocket::replace(writer, newSocket);
         session->post(
             [self = std::move(self), newSocket = std::move(newSocket), result = std::move(result),
              cl = std::move(cl)]() mutable
             {
                auto& trace      = self->trace;
                auto& queryTimes = self->queryTimes;
                auto  endTime    = steady_clock::now();
                auto& logger     = self->session->logger;
                BOOST_LOG_SCOPED_LOGGER_TAG(logger, "Trace", std::move(trace));

                // TODO: consider bundling into a single attribute
                BOOST_LOG_SCOPED_LOGGER_TAG(logger, "PackTime", queryTimes.packTime);
                BOOST_LOG_SCOPED_LOGGER_TAG(logger, "ServiceLoadTime", queryTimes.serviceLoadTime);
                BOOST_LOG_SCOPED_LOGGER_TAG(logger, "DatabaseTime", queryTimes.databaseTime);
                BOOST_LOG_SCOPED_LOGGER_TAG(logger, "WasmExecTime", queryTimes.wasmExecTime);
                BOOST_LOG_SCOPED_LOGGER_TAG(logger, "ResponseTime",
                                            std::chrono::duration_cast<std::chrono::microseconds>(
                                                endTime - queryTimes.startTime));
                (*self->session)(
                    websocket_upgrade{}, std::move(self->req),
                    [newSocket = std::move(newSocket), cl = std::move(cl)](auto&& socket) mutable
                    {
                       WebSocket::setImpl(
                           cl, std::move(newSocket),
                           std::make_unique<WebSocketImpl<std::remove_cvref_t<decltype(socket)>>>(
                               std::move(socket)));
                    },
                    websocket::stream_base::decorator(
                        [reply = std::move(result)](auto& rep)
                        {
                           for (const auto& h : reply.headers)
                           {
                              if (h.matches("Sec-WebSocket-Accept") || h.matches("Upgrade") ||
                                  h.matches("Sec-WebSocket-Extensions"))
                              {
                                 // Beast sets these headers
                              }
                              else if (h.matches(blockHeader) || h.matches(blockIdHeader))
                              {
                                 // Only the node says which block an answer
                                 // was read at, and an upgrade is not one
                              }
                              else if (h.matches("Connection"))
                              {
                                 // Connection may contain additional tokens besides websocket
                                 rep.set(bhttp::field::connection, h.value);
                              }
                              else
                              {
                                 rep.insert(h.name, h.value);
                              }
                           }
                        }));
             });
      }
      virtual SocketInfo info() const override
      {
         return HttpSocketInfo{
             .endpoint = session->remote_endpoint(),
             .tls      = session->is_secure() ? std::optional{TLSInfo{}} : std::nullopt};
      }

      void runNativeHandler(auto&& request_handler, auto&& callback)
      {
         session->pause_read    = true;
         auto post_back_to_http = [callback = static_cast<decltype(callback)>(callback),
                                   session  = session](auto&& result) mutable
         {
            auto* p = session.get();
            p->post(
                [callback = std::move(callback), session = std::move(session),
                 result = static_cast<decltype(result)>(result)]() mutable
                {
                   session->pause_read = false;
                   (*session)(callback(std::move(result)));
                   if (session->can_read())
                      session->do_read();
                });
         };
         if constexpr (function_arg_count<std::remove_cvref_t<decltype(request_handler)>> == 2)
         {
            request_handler(std::move(req.body()), std::move(post_back_to_http));
         }
         else
         {
            request_handler(std::move(post_back_to_http));
         }
      }

      // The result should be a variant with a std::string representing an error
      void runNativeHandlerJson(auto&& request_handler)
      {
         runNativeHandler(
             request_handler,
             [builder = HttpReplyBuilder{session->server, req, session->is_secure()}](auto&& result)
             {
                return std::visit(
                    [&](auto& body)
                    {
                       if constexpr (!std::is_same_v<std::decay_t<decltype(body)>, std::string>)
                       {
                          std::vector<char> data;
                          if (auto status = psio::encode_json_checked(psio::ijson{}, body, data);
                              !status.ok())
                             return builder.error(bhttp::status::internal_server_error,
                                                  std::string(status.error().what));
                          return builder.ok(std::move(data), "application/json");
                       }
                       else
                       {
                          return builder.error(bhttp::status::internal_server_error, body);
                       }
                    },
                    result);
             });
      }

      // Anything that can serialized as json
      void runNativeHandlerJsonNoFail(auto&& request_handler)
      {
         runNativeHandler(
             request_handler,
             [builder = HttpReplyBuilder{session->server, req, session->is_secure()}](auto&& result)
             {
                std::vector<char> data;
                if (auto status = psio::encode_json_checked(psio::ijson{}, result, data);
                    !status.ok())
                   return builder.error(bhttp::status::internal_server_error,
                                        std::string(status.error().what));
                return builder.ok(std::move(data), "application/json");
             });
      }

      // optional<string>
      void runNativeHandlerNoContent(auto&& request_handler)
      {
         runNativeHandler(request_handler,
                          [builder = HttpReplyBuilder{session->server, req, session->is_secure()}](auto&& result)
                          {
                             if (result)
                             {
                                return builder.error(bhttp::status::internal_server_error, *result);
                             }
                             else
                             {
                                return builder.okNoContent();
                             }
                          });
      }

      // variant<string, function<vector<char>()>>
      void runNativeHandlerGeneric(auto& request_handler, const char* content_type)
      {
         runNativeHandler(
             request_handler,
             [builder = HttpReplyBuilder{session->server, req, session->is_secure()}, content_type](auto&& result)
             {
                return std::visit(
                    [&](auto& body)
                    {
                       if constexpr (!std::is_same_v<std::decay_t<decltype(body)>, std::string>)
                       {
                          return builder.ok(body(), content_type);
                       }
                       else
                       {
                          return builder.error(bhttp::status::internal_server_error, body);
                       }
                    },
                    result);
             });
      }

      void runNativeHandlerGenericNoFail(auto& request_handler, const char* content_type)
      {
         runNativeHandler(request_handler, [builder = HttpReplyBuilder{session->server, req, session->is_secure()},
                                            content_type](auto&& result)
                          { return builder.ok(result(), content_type); });
      };

      void handleNativeRequest()
      {
         server_state&      server = session->server;
         http_session_base& send   = *session;
         HttpReplyBuilder   builder{server, req, send.is_secure()};
         auto [req_host, req_target] = parse_request_target(req);

         session->pause_read = false;

         constexpr std::string_view healthPrefix = "/native/admin/health/";
         // State deltas for a node that joins (psibase/deltaJoin.hpp)
         constexpr std::string_view deltaStreamTarget  = stateDeltaStreamTarget;
         constexpr std::string_view deltaStreamsTarget = stateDeltaStreamsTarget;
         constexpr std::string_view deltaPrefix        = stateDeltaTarget;
         constexpr std::string_view deltaProofPrefix   = deltaSetProofTarget;

         // Used for requests that are not subject to CORS such as websockets
         auto forbidCrossOrigin = [this, &req_host, &send, &builder]()
         {
            if (auto iter = req.find(bhttp::field::origin); iter != req.end())
            {
               const auto& origin = iter->value();
               if (origin == "null" || remove_scheme(origin) != req_host)
               {
                  send(builder.error(bhttp::status::bad_request, "Cross origin request refused"));
                  return true;
               }
            }
            return false;
         };

         if (req_target == "/native/admin/push_boot" && server.http_config->push_boot_async)
         {
            if (req.method() != bhttp::verb::post)
            {
               return send(builder.methodNotAllowed(req.target(), req.method_string(), "POST"));
            }

            if (auto content_type = req.find(bhttp::field::content_type); content_type != req.end())
            {
               if (content_type->value() != "application/octet-stream")
               {
                  return send(builder.error(bhttp::status::unsupported_media_type,
                                            "Content-Type must be application/octet-stream\n"));
               }
            }

            if (forbidCrossOrigin())
            {
               return;
            }

            runNativeHandlerJson(server.http_config->push_boot_async);
         }  // push_boot
         else if (req_target == "/native/admin/status")
         {
            if (req.method() == bhttp::verb::get)
            {
               auto status = server.http_config->status.load();
               if (status.needgenesis)
               {
                  if (!server.sharedState->needGenesis())
                  {
                     status = atomic_set_field(server.http_config->status,
                                               [](auto& tmp) { tmp.needgenesis = false; });
                  }
               }
               std::vector<char> body;
               psio::to_ijson(statusNames(status), body);
               send(builder.ok(std::move(body), "application/json"));
            }
            else
            {
               send(builder.methodNotAllowed(req.target(), req.method_string(), "GET"));
            }
         }
         else if (req_target == "/native/admin/perf" && server.http_config->get_perf)
         {
            if (req.method() != bhttp::verb::get)
            {
               return send(builder.methodNotAllowed(req.target(), req.method_string(), "GET"));
            }
            runNativeHandlerGenericNoFail(server.http_config->get_perf, "application/json");
         }
         else if (req_target == "/native/admin/metrics" && server.http_config->get_metrics)
         {
            if (req.method() != bhttp::verb::get)
            {
               return send(builder.methodNotAllowed(req.target(), req.method_string(), "GET"));
            }
            runNativeHandlerGenericNoFail(
                server.http_config->get_metrics,
                "application/openmetrics-text; version=1.0.0; charset=utf-8");
         }
         else if (req_target == "/native/admin/log" && websocket::is_upgrade(req))
         {
            if (forbidCrossOrigin())
               return;
            send.pause_read = true;
            send(websocket_upgrade{}, std::move(req),
                 [&server](auto&& stream)
                 {
                    using stream_type = std::decay_t<decltype(stream)>;
                    auto session =
                        std::make_shared<websocket_log_session<stream_type>>(std::move(stream));
                    server.register_connection(session);
                    websocket_log_session<stream_type>::run(std::shared_ptr{session});
                 });
         }
         else if (req_target == deltaStreamTarget && server.http_config->delta_stream)
         {
            // The stream of state deltas for a node that joins
            // (doc/consensus/state-deltas.md, "The stream"). An admin
            // target like every /native/admin target.
            if (req.method() != bhttp::verb::get)
               return send(builder.methodNotAllowed(req.target(), req.method_string(), "GET"));
            if (!websocket::is_upgrade(req))
               return send(builder.error(
                   bhttp::status::bad_request,
                   "The stream of state deltas is a WebSocket: an upgrade is required"));
            if (forbidCrossOrigin())
               return;
            send.pause_read = true;
            send(websocket_upgrade{}, std::move(req),
                 [&server, config = server.http_config->delta_stream](auto&& stream)
                 {
                    using stream_type = std::decay_t<decltype(stream)>;
                    auto session = std::make_shared<websocket_delta_stream_session<stream_type>>(
                        std::move(stream), config);
                    server.register_connection(session);
                    websocket_delta_stream_session<stream_type>::run(std::move(session));
                 });
         }
         else if (req_target == deltaStreamsTarget && server.http_config->delta_stream)
         {
            if (req.method() != bhttp::verb::get)
               return send(builder.methodNotAllowed(req.target(), req.method_string(), "GET"));
            // The streams' threads that have not ended, and the delta
            // messages read from the files for all of them so far
            const auto&       deltas = *server.http_config->delta_stream;
            const std::string text   = "{\"threads\":" + std::to_string(deltas.threads->now()) +
                                       ",\"read\":" + std::to_string(deltas.read ? deltas.read() : 0) +
                                       "}";
            send(builder.ok(std::vector<char>(text.begin(), text.end()), "application/json"));
         }
         else if (req_target == stateDeltaSetTarget && server.http_config->delta_stream &&
                  server.http_config->delta_stream->set)
         {
            if (req.method() != bhttp::verb::get)
               return send(builder.methodNotAllowed(req.target(), req.method_string(), "GET"));
            // A read of one file on this thread: nothing waits for the
            // merge thread.
            const std::string text = server.http_config->delta_stream->set();
            send(builder.ok(std::vector<char>(text.begin(), text.end()), "application/json"));
         }
         else if (req_target == deltaSetAttestedTarget && server.http_config->delta_stream &&
                  server.http_config->delta_stream->attested)
         {
            if (req.method() != bhttp::verb::get)
               return send(builder.methodNotAllowed(req.target(), req.method_string(), "GET"));
            // Read on this thread, from the state at the head: neither
            // the chain nor a stream waits.
            const std::string text = server.http_config->delta_stream->attested();
            send(builder.ok(std::vector<char>(text.begin(), text.end()), "application/json"));
         }
         else if (req_target == rsStatusTarget && server.http_config->get_rs_status)
         {
            if (req.method() != bhttp::verb::get)
               return send(builder.methodNotAllowed(req.target(), req.method_string(), "GET"));
            runNativeHandlerGenericNoFail(server.http_config->get_rs_status, "application/json");
         }
         else if (req_target.starts_with(deltaPrefix) && server.http_config->delta_stream &&
                  server.http_config->delta_stream->get)
         {
            if (req.method() != bhttp::verb::get)
               return send(builder.methodNotAllowed(req.target(), req.method_string(), "GET"));
            // Read on this thread: neither the chain nor a stream waits.
            std::optional<std::vector<char>> body;
            try
            {
               body = server.http_config->delta_stream->get(
                   std::string_view{req_target.data() + deltaPrefix.size(),
                                    req_target.size() - deltaPrefix.size()});
            }
            catch (std::exception& e)
            {
               return send(builder.error(bhttp::status::internal_server_error, e.what()));
            }
            if (!body)
               return send(builder.notFound(req.target()));
            send(builder.ok(std::move(*body), "application/octet-stream"));
         }
         else if (req_target.starts_with(deltaProofPrefix) && server.http_config->delta_stream &&
                  server.http_config->delta_stream->proof)
         {
            if (req.method() != bhttp::verb::get)
               return send(builder.methodNotAllowed(req.target(), req.method_string(), "GET"));
            // Made on this thread, from the node's records and its block
            // log: neither the chain nor a stream waits.
            std::optional<std::vector<char>> body;
            try
            {
               body = server.http_config->delta_stream->proof(
                   std::string_view{req_target.data() + deltaProofPrefix.size(),
                                    req_target.size() - deltaProofPrefix.size()});
            }
            catch (std::exception& e)
            {
               return send(builder.error(bhttp::status::internal_server_error, e.what()));
            }
            if (!body)
               return send(builder.notFound(req.target()));
            send(builder.ok(std::move(*body), "application/octet-stream"));
         }
         else if (req_target.starts_with(healthPrefix) && server.http_config->health)
         {
            // Database health (gofractally/psibase#2396;
            // doc/node-files/health-ring.md). Admin requests like every
            // /native/admin target: the admin service has let them through.
            auto&            health = server.http_config->health;
            std::string_view rest{req_target.data() + healthPrefix.size(),
                                  req_target.size() - healthPrefix.size()};
            auto             mark  = rest.find('?');
            auto             name  = rest.substr(0, mark);
            auto             query = mark == std::string_view::npos ? std::string_view{}
                                                                    : rest.substr(mark + 1);
            if (name == "stream")
            {
               if (req.method() != bhttp::verb::get)
                  return send(builder.methodNotAllowed(req.target(), req.method_string(), "GET"));
               if (!websocket::is_upgrade(req))
                  return send(
                      builder.error(bhttp::status::bad_request,
                                    "The health stream is a WebSocket: an upgrade is required"));
               if (forbidCrossOrigin())
                  return;
               send.pause_read = true;
               send(websocket_upgrade{}, std::move(req),
                    [&server, health](auto&& stream)
                    {
                       using stream_type = std::decay_t<decltype(stream)>;
                       auto session = std::make_shared<websocket_health_session<stream_type>>(
                           std::move(stream));
                       server.register_connection(session);
                       // The sampler thread sends it the backfill and what
                       // follows; nothing of the stream runs on this
                       // thread after this.
                       websocket_health_session<stream_type>::run(std::move(session), *health);
                    });
            }
            else if (name == "range")
            {
               if (req.method() != bhttp::verb::get)
                  return send(builder.methodNotAllowed(req.target(), req.method_string(), "GET"));
               psibase::health::RangePlan plan;
               if (auto why = psibase::health::parseRangeQuery(query, health->rangeSpan(), plan);
                   !why.empty())
                  return send(builder.error(bhttp::status::bad_request, why));
               // Read from the ring with positioned reads on this thread:
               // no lock, and neither the chain nor the sampler waits.
               try
               {
                  send(builder.ok(health->range(plan), "application/octet-stream"));
               }
               catch (std::exception& e)
               {
                  send(builder.error(bhttp::status::internal_server_error, e.what()));
               }
            }
            else if (name == "recorder")
            {
               auto body = [](bool enabled)
               {
                  return to_vector(enabled ? std::string_view{"{\"enabled\":true}"}
                                           : std::string_view{"{\"enabled\":false}"});
               };
               if (req.method() == bhttp::verb::get)
               {
                  send(builder.ok(body(health->enabled()), "application/json"));
               }
               else if (req.method() == bhttp::verb::put)
               {
                  if (req[bhttp::field::content_type] != "application/json")
                     return send(builder.error(bhttp::status::unsupported_media_type,
                                               "Content-Type must be application/json\n"));
                  // A JSON object with the one member `enabled`, a boolean
                  std::optional<bool> wanted;
                  rapidjson::Document doc;
                  doc.Parse<rapidjson::kParseValidateEncodingFlag>(req.body().data(),
                                                                   req.body().size());
                  if (!doc.HasParseError() && doc.IsObject() && doc.MemberCount() != 0)
                  {
                     // (a member given twice is one member: the last value)
                     bool only = true;
                     for (const auto& member : doc.GetObject())
                        only = only && std::string_view{member.name.GetString(),
                                                        member.name.GetStringLength()} == "enabled";
                     const auto& last = (doc.MemberEnd() - 1)->value;
                     if (only && last.IsBool())
                        wanted = last.GetBool();
                  }
                  if (!wanted)
                     return send(builder.error(
                         bhttp::status::bad_request,
                         "The body must be {\"enabled\":true} or {\"enabled\":false}"));
                  // The sampler thread makes or removes the ring; the
                  // setting goes to the config file.
                  auto change = health->setRecorder(*wanted);
                  if (!change)
                     return send(builder.error(bhttp::status::conflict,
                                               psibase::health::Service::spanIsZero));
                  std::string text = *wanted ? "{\"enabled\":true" : "{\"enabled\":false";
                  if (change->removed)
                     text += ",\"removed\":true";
                  if (!change->persisted)
                     text += ",\"persisted\":false";
                  text += "}";
                  send(builder.ok(to_vector(std::string_view{text}), "application/json"));
               }
               else
               {
                  send(builder.methodNotAllowed(req.target(), req.method_string(), "GET, PUT"));
               }
            }
            else if (name == "info")
            {
               // The constants of the format and the store's sizes
               // (psibase::health::infoBody)
               if (req.method() != bhttp::verb::get)
                  return send(builder.methodNotAllowed(req.target(), req.method_string(), "GET"));
               if (auto body = health->info())
                  send(builder.ok(std::move(*body), "application/json"));
               else
                  send(builder.error(bhttp::status::service_unavailable,
                                     "The store's sizes are not known"));
            }
            else
            {
               send(builder.notFound(req.target()));
            }
         }
         else if (req_target == "/native/admin/keys")
         {
            if (req.method() == bhttp::verb::get)
            {
               runNativeHandlerGenericNoFail(server.http_config->get_keys, "application/json");
            }
            else if (req.method() == bhttp::verb::post)
            {
               if (req[bhttp::field::content_type] != "application/json")
               {
                  return send(builder.error(bhttp::status::unsupported_media_type,
                                            "Content-Type must be application/json\n"));
               }

               runNativeHandlerGeneric(server.http_config->new_key, "application/json");
            }
            else
            {
               send(builder.methodNotAllowed(req.target(), req.method_string(), "GET, POST"));
            }
            return;
         }
         else if (req_target == "/native/admin/keys/prove")
         {
            if (req.method() != bhttp::verb::post)
            {
               return send(builder.methodNotAllowed(req.target(), req.method_string(), "POST"));
            }
            if (req[bhttp::field::content_type] != "application/json")
            {
               return send(builder.error(bhttp::status::unsupported_media_type,
                                         "Content-Type must be application/json\n"));
            }
            if (!server.http_config->prove_key)
            {
               return send(builder.notFound(req.target()));
            }
            // The handler chooses the status: a node that does not hold
            // the key answers 404 with the reason
            runNativeHandler(
                server.http_config->prove_key,
                [builder =
                     HttpReplyBuilder{session->server, req, session->is_secure()}](auto&& result)
                {
                   if (result.status == 200)
                      return builder.ok(std::move(result.body), "application/json");
                   return builder.error(static_cast<bhttp::status>(result.status),
                                        std::string_view{result.body.data(), result.body.size()});
                });
         }
         else if (req_target == "/native/admin/keys/devices")
         {
            if (req.method() != bhttp::verb::get)
            {
               send(builder.methodNotAllowed(req.target(), req.method_string(), "GET"));
            }
            runNativeHandlerGeneric(server.http_config->get_pkcs11_tokens, "application/json");
         }
         else if (req_target == "/native/admin/keys/unlock")
         {
            if (req.method() != bhttp::verb::post)
            {
               send(builder.methodNotAllowed(req.target(), req.method_string(), "POST"));
            }
            if (req[bhttp::field::content_type] != "application/json")
            {
               return send(builder.error(bhttp::status::unsupported_media_type,
                                         "Content-Type must be application/json\n"));
            }
            runNativeHandlerNoContent(server.http_config->unlock_keyring);
         }
         else if (req_target == "/native/admin/keys/lock")
         {
            if (req.method() != bhttp::verb::post)
            {
               send(builder.methodNotAllowed(req.target(), req.method_string(), "POST"));
            }
            if (req[bhttp::field::content_type] != "application/json")
            {
               return send(builder.error(bhttp::status::unsupported_media_type,
                                         "Content-Type must be application/json\n"));
            }
            runNativeHandlerNoContent(server.http_config->lock_keyring);
         }
         else
         {
            return send(builder.notFound(req.target()));
         }
      }

      http_session_base::request_type    req;
      std::shared_ptr<http_session_base> session;
      F                                  callback;
      E                                  err;
      TransactionTrace                   trace;
      QueryTimes                         queryTimes;
      std::atomic<bool>                  replySent{false};
      // The request's own run of `serve` is running (onServeFailed)
      std::atomic<bool> inServe{false};
   };

   template <typename F, typename E>
   auto makeHttpSocket(http_session_base::request_type&& req, http_session_base& send, F&& f, E&& e)
   {
      return std::make_shared<HttpSocket<std::decay_t<F>, std::decay_t<E>>>(
          std::move(req), send.shared_from_this(), std::forward<F>(f), std::forward<E>(e));
   }

   namespace
   {
      // Usage metering (gofractally/psibase#2270).

      // The size of a request as the client sent it, near enough: the
      // request line, the header fields and the body. Taken from the parsed
      // message, not from the read, which can run into the next request of
      // a pipelining client.
      std::uint64_t requestBytes(const http_session_base::request_type& req)
      {
         // "METHOD target HTTP/1.1\r\n" and the empty line
         std::uint64_t result = req.method_string().size() + req.target().size() + 12 + 2;
         for (const auto& field : req)
            // "name: value\r\n"
            result += field.name_string().size() + field.value().size() + 4;
         return result + req.body().size();
      }

      // The record an unauthenticated request is charged to: the client's
      // address, kept with the connection (UsageConnection). Forwarding
      // headers are looked at only if the transport peer is a trusted
      // proxy, and resolved again only when they differ from the last
      // request's. Otherwise a request costs nothing here.
      const std::shared_ptr<UsageRecord>& resolveUsage(UsageMeter&                            meter,
                                                       const http_session_base::request_type& req,
                                                       http_session_base&                     session)
      {
         static const std::shared_ptr<UsageRecord> none;
         if (!meter.enabled())
            return none;
         auto& connection = session.usage_connection;
         bool  trusted    = connection.trusted(meter,
                                               [&]() -> std::optional<SocketEndpoint>
                                               {
                                                  try
                                                  {
                                                     return session.remote_endpoint();
                                                  }
                                                  catch (...)
                                                  {
                                                     // The peer is gone; its
                                                     // requests are still counted
                                                     return std::nullopt;
                                                  }
                                               });
         // Proxies send one or two of these; more than fit are not believed
         std::array<UsageConnection::ForwardedHeader, 8> forwarded;
         std::size_t                                     count = 0;
         if (trusted)
         {
            for (const auto& field : req)
            {
               auto name = field.name_string();
               if (boost::beast::iequals(name, "forwarded") ||
                   boost::beast::iequals(name, "x-forwarded-for"))
               {
                  if (count == forwarded.size())
                  {
                     count = 0;
                     break;
                  }
                  auto value         = field.value();
                  forwarded[count++] = {{name.data(), name.size()}, {value.data(), value.size()}};
               }
            }
         }
         return connection.record(meter, std::span{forwarded}.first(count));
      }

      // The time a client gave its request, if it gave one: the header
      // Psibase-Query-Budget, decimal milliseconds
      // (`Psibase-Query-Budget: 1.5`), at most a day. A value that is not
      // a positive number is no hint. The rule is the Rust node's
      // (rust/node/psinode-http, threads.rs: budget_hint), and so is what
      // counts as a number: a sign, digits with or without a point, an
      // exponent; nothing before or after it but spaces.
      std::optional<RunClock::duration> queryBudgetHint(const http_session_base::request_type& req)
      {
         auto iter = req.find("Psibase-Query-Budget");
         if (iter == req.end())
            return {};
         std::string_view word{iter->value().data(), iter->value().size()};
         auto             blank = [](char c) { return c == ' ' || c == '\t'; };
         while (!word.empty() && blank(word.front()))
            word.remove_prefix(1);
         while (!word.empty() && blank(word.back()))
            word.remove_suffix(1);
         // (from_chars reads no plus sign)
         if (word.size() > 1 && word.front() == '+' && word[1] != '-')
            word.remove_prefix(1);
         double millis  = 0;
         auto [end, ec] = std::from_chars(word.data(), word.data() + word.size(), millis);
         if (word.empty() || ec != std::errc{} || end != word.data() + word.size())
            return {};
         if (!std::isfinite(millis) || !(millis > 0))
            return {};
         return RunClock::duration{
             static_cast<RunClock::rep>(std::min(millis, 86'400'000.0) * 1e6)};
      }

      // The limit of a run of `serve` for a request: http-timeout if the
      // node has one, and the client's hint if that is less
      // (threads.rs: worker_limit). Neither: no limit.
      std::optional<RunClock::duration> serveLimit(std::int64_t                      idleTimeoutUs,
                                                   std::optional<RunClock::duration> hint)
      {
         if (idleTimeoutUs < 0)
            return hint;
         // (a timeout too long to count in nanoseconds is the longest there is)
         constexpr std::int64_t most = RunClock::duration::max().count() / 1000;
         RunClock::duration     node{std::min(idleTimeoutUs, most) * 1000};
         return hint ? std::min(node, *hint) : node;
      }
   }  // namespace

   // This function produces an HTTP response for the given
   // request. The type of the response object depends on the
   // contents of the request, so the interface requires the
   // caller to pass a generic lambda for receiving the response.
   void handle_request(server_state&                     server,
                       http_session_base::request_type&& req,
                       http_session_base&                send)
   {
      auto [req_host, req_target] = parse_request_target(req);
      HttpReplyBuilder builder{server, req, send.is_secure()};

      // Usage metering: one request, its bytes, and the wall clock of this
      // function, charged when it returns to whoever the request belongs
      // to by then: the client's address, or the account if the request
      // turned out to be authenticated while it was served.
      auto usageStart = steady_clock::now();
      if (!send.usage_meter)
         send.usage_meter = server.sharedState->usage();
      UsageMeter* const usageMeter = send.usage_meter.get();
      // Refers to the connection's own copy: no reference count is touched
      const std::shared_ptr<UsageRecord>& usageRecord = resolveUsage(*usageMeter, req, send);
      if (send.usage != usageRecord)
         send.usage = usageRecord;
      std::shared_ptr<Socket> usageSocket;
      send.reply_usage.reset();
      psibase::finally chargeUsage{
          [&, bytes = usageRecord ? requestBytes(req) : 0]
          {
             if (!usageRecord)
                return;
             // The socket's record if the request became an account's
             // while it was served; otherwise the connection's, uncopied.
             std::shared_ptr<UsageRecord> changed;
             if (usageSocket)
                changed = usageSocket->usageUnless(usageRecord.get());
             UsageRecord* who = changed ? changed.get() : usageRecord.get();
             who->add(UsageField::requests, 1);
             who->add(UsageField::bytesIn, bytes);
             who->add(UsageField::requestNs, steady_clock::now() - usageStart);
          }};

      try
      {
         std::shared_lock l{server.http_config->mutex};
         if (req_target == "")
         {
            return send(builder.badRequest("Invalid request target"));
         }
         else
         {
            auto [host, port] = split_port(req_host);

            // The one reading of the clock at the start of a request
            auto        startTime = usageStart;
            HttpRequest data;
            for (auto iter = req.begin(); iter != req.end(); ++iter)
            {
               auto header =
                   HttpHeader{std::string(iter->name_string()), std::string(iter->value())};

               if (header.matches("Sec-WebSocket-Extensions"))
               {
                  // TODO: pass through any extensions that we recognize
               }
               else if (!is_private_header(header.name))
               {
                  data.headers.emplace_back(std::move(header));
               }
            }

            if (req.method() == bhttp::verb::get)
               data.method = "GET";
            else if (req.method() == bhttp::verb::post)
               data.method = "POST";
            else if (req.method() == bhttp::verb::head)
               data.method = "HEAD";
            else if (req.method() == bhttp::verb::put)
               data.method = "PUT";
            else if (req.method() == bhttp::verb::delete_)
               data.method = "DELETE";
            else if (req.method() == bhttp::verb::options)
               data.method = "OPTIONS";
            else
               return send(builder.methodNotAllowed(req.target(), req.method_string(),
                                                    "GET, POST, OPTIONS", true));
            data.host        = {host.begin(), host.size()};
            data.target      = std::string(req_target);
            data.contentType = (std::string)req[bhttp::field::content_type];
            // host and contentType are declared UTF-8 (HttpRequest in Rpc.hpp), and a
            // header value may hold any byte above 0x7F. Refuse such a request here:
            // packing does not check it (psio::to_pssz is the fast write), and the
            // service would only refuse the arguments at dispatch, as a failed action.
            // (The method is one of the literals above, and a header name is a token,
            // which the parser has already limited to ASCII.)
            if (!psio::utf8_spec::validate(data.host).ok())
               return send(builder.badRequest("The Host header is not valid UTF-8"));
            if (!psio::utf8_spec::validate(data.contentType).ok())
               return send(builder.badRequest("The Content-Type header is not valid UTF-8"));
            data.body        = req.body();

            // How long this request's run of `serve` may take
            const auto limit =
                serveLimit(server.http_config->idle_timeout_us.load(), queryBudgetHint(req));

            // Do not use any reconfigurable members of server.http_config after this point
            l.unlock();

            auto system = server.sharedState->getSystemContext();

            psibase::finally f{[&]() { server.sharedState->addSystemContext(std::move(system)); }};
            BlockContext  bc{*system, system->sharedDatabase.getHead(),
                            system->sharedDatabase.createWriter(), true};
            bc.start();
            // Runs posted while this request is served are charged to it
            bc.usage = usageRecord;

            auto socket = makeHttpSocket(
                std::move(req), send,
                [builder](HttpReply&& reply, const BlockStamp* head)
                {
                   bhttp::response<bhttp::vector_body<char>> res{
                       bhttp::int_to_status(static_cast<std::uint16_t>(reply.status)),
                       builder.req_version};
                   res.set(bhttp::field::server, BOOST_BEAST_VERSION_STRING);
                   for (auto& h : reply.headers)
                   {
                      // A reply may set several cookies; any other header
                      // appears once.
                      if (boost::beast::iequals(h.name, "set-cookie"))
                         res.insert(h.name, h.value);
                      else
                         res.set(h.name, h.value);
                   }
                   res.set(bhttp::field::content_type, reply.contentType);
                   stampBlock(res, head);
                   builder.fixSiblingCors(res);
                   builder.setKeepAlive(res);
                   res.body() = std::move(reply.body);
                   res.prepare_payload();
                   return res;
                },
                [builder](const std::string& message, bool refusal)
                {
                   // A write of the host configuration that the node
                   // refuses by rule is the caller's doing, not a failure
                   // of the node: 403
                   auto status = !refusal && message.starts_with(hostConfigRefused)
                                     ? bhttp::status::forbidden
                                     : bhttp::status::internal_server_error;
                   auto res    = builder.error(status, message, false,
                                               refusal ? "application/json" : "text/html");
                   builder.failureForSibling(res);
                   return res;
                });
            socket->setUsage(usageRecord);
            usageSocket = socket;
            usageMeter->enforceQuota(usageRecord);

            {
               SignedTransaction  trx;
               TransactionContext tc{bc, trx, socket->trace, DbMode::rpc()};
               // A run that is still going at its limit is stopped by the
               // watchdog (as a transaction is at its own): `serve` fails
               // with the timeout, and a request that has not been
               // answered by then is answered with the refusal, as for any
               // run of `serve` that failed. One that had its reply sent
               // has its reply. The limit is of the run: the time a
               // service is compiled or loaded in is not in it.
               if (limit)
                  tc.setWatchdog(*limit);
               ActionTrace&       atrace        = socket->trace.actionTraces.emplace_back();
               auto               startExecTime = steady_clock::now();

               system->sockets->add(*bc.writer, socket, &tc.ownedSockets);
               // these can't throw and should run iff sockets->add succeeds
               send.pause_read = true;
               auto setStatus  = psibase::finally(
                   [&]
                   {
                      auto endExecTime = steady_clock::now();

                      socket->queryTimes.packTime =
                          std::chrono::duration_cast<std::chrono::microseconds>(startExecTime -
                                                                                 startTime);
                      socket->queryTimes.serviceLoadTime =
                          std::chrono::duration_cast<std::chrono::microseconds>(
                              endExecTime - startExecTime - tc.getBillableTime());
                      socket->queryTimes.databaseTime =
                          std::chrono::duration_cast<std::chrono::microseconds>(tc.databaseTime);
                      socket->queryTimes.wasmExecTime =
                          std::chrono::duration_cast<std::chrono::microseconds>(
                              tc.getBillableTime() - tc.databaseTime);
                      socket->queryTimes.startTime = startTime;
                   });

               try
               {
                  Action action{
                      .sender  = AccountNumber(),
                      .service = proxyServiceNum,
                      .rawData = psio::to_pssz(std::tuple(socket->id, std::move(data))),
                  };
                  // (for onServeFailed: the run is this request's own)
                  socket->inServe = true;
                  auto ranServe   = psibase::finally([&] { socket->inServe = false; });
                  tc.execServe(action, atrace);
               }
               catch (std::exception& e)
               {
                  socket->trace.error = e.what();
               }
               catch (...)
               {
                  socket->trace.error = "unknown error";
               }
            }
            // If the reply was deferred, send a separate log message for the
            // call to serve. Otherwise, the trace is reported with the response.
            if (!socket->replySent.load())
            {
               socket->heldByService();
               auto trace = std::move(socket->trace);
               socket->trace.error.reset();
               auto  error  = trace.error;
               auto& logger = send.logger;
               BOOST_LOG_SCOPED_LOGGER_TAG(logger, "Trace", std::move(trace));
               if (error)
                  PSIBASE_LOG(logger, warning)
                      << proxyServiceNum.str() << "::serve failed: " << *error;
               else
                  PSIBASE_LOG(logger, debug) << proxyServiceNum.str() << "::serve succeeded";
            }
         }
      }
      catch (const std::exception& e)
      {
         return send(builder.error(bhttp::status::internal_server_error,
                                   "exception: " + std::string(e.what())));
      }
      catch (...)
      {
         // TODO: elog("query failed: unknown exception");
         return send(builder.error(bhttp::status::internal_server_error,
                                   "query failed: unknown exception\n"));
      }
   }  // handle_request

}  // namespace psibase::http
