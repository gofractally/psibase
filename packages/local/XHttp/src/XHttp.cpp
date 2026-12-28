#include <services/local/XHttp.hpp>

#include <psibase/HttpHeaders.hpp>
#include <psibase/WebSocket.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/webServices.hpp>
#include <services/local/XAdmin.hpp>
#include <services/local/XDb.hpp>
#include <services/local/XSites.hpp>
#include <services/system/HttpServerRequest.hpp>
#include <services/system/RTransact.hpp>

using namespace psibase;
using namespace LocalService;
using namespace SystemService;

namespace
{
   struct TempPendingRequestRow
   {
      std::int32_t                              socket;
      psibase::AccountNumber                    owner;
      std::optional<std::vector<AccountNumber>> prevOwners;
      // The request carried a sign-in token that was passed over: its
      // reply says so (signPassedOver). As in HeldRequestRow, which this
      // row becomes while the reply is kept back.
      std::optional<bool> tokenPassedOver;
      PSIO_REFLECT(TempPendingRequestRow, socket, owner, prevOwners, tokenPassedOver)
   };
   using TempPendingRequestTable =
       psibase::Table<TempPendingRequestRow, &TempPendingRequestRow::socket>;

   // This is used to store outgoing HTTP requests before their callbacks are set.
   struct TempResponseHandlerRow
   {
      std::int32_t           socket;
      SocketType             type;
      psibase::AccountNumber service;
   };
   PSIO_REFLECT(TempResponseHandlerRow, socket, type, service)
   using TempResponseHandlerTable = Table<TempResponseHandlerRow, &TempResponseHandlerRow::socket>;

   using Temporary = TemporaryTables<TempPendingRequestTable, TempResponseHandlerTable>;

   std::string_view getRootHost(std::string_view host)
   {
      static std::vector<std::string> hosts = to<XAdmin>().options().hosts;
      std::string_view                result;

      // Find the most specific host name that matches the request
      for (const auto& name : hosts)
      {
         if (host.ends_with(name) &&
             (host.size() == name.size() || host[host.size() - name.size() - 1] == '.'))
         {
            if (name.size() > result.size())
            {
               result = name;
            }
         }
      }
      using namespace std::literals::string_view_literals;
      // Special hostname that is not valid HTTP syntax, used by psinode
      // and psitest for internally generated requests that should
      // work even when there is no host name configured.
      if (result.empty() && host == "\0"sv || host.ends_with(".\0"sv))
         result = "\0"sv;
      // If there isn't a matching host, default to the first host
      if (result.empty() && !hosts.empty())
      {
         result = hosts.front();
      }
      return result;
   }

   bool hasTls(const SocketInfo& info)
   {
      return std::visit(
          [](const auto& i) -> bool
          {
             if constexpr (requires { i.tls; })
                return i.tls.has_value();
             else
                return false;
          },
          info);
   }

   std::string getUrl(const HttpRequestRef&       req,
                      std::int32_t                 socket,
                      std::string_view             rootHost,
                      std::optional<AccountNumber> subdomain = {})
   {
      std::string location;
      // A read needs no section: outside one it is a read of what was
      // published last and takes no lock (gofractally/psibase#2276).
      auto socketRow = Native::session(KvMode::read).open<SocketTable>().get(socket);
      // The scheme a proxy names is taken on the UNIX socket only (see
      // insecureTransport): on a TLS connection it is a client's word.
      bool tls = hasTls(socketRow.value().info);
      if (auto proto = tls ? std::optional<std::string>{} : forwardedProto(req))
         location += *proto + "://";
      else if (tls)
         location += "https://";
      else
         location += "http://";
      if (subdomain)
      {
         location += subdomain->str();
         location += '.';
      }
      location += rootHost;
      if (auto host = req.getHeader("host"))
      {
         if (auto pos = host->rfind(':'); pos != std::string::npos)
         {
            if (host->find(']', pos) == std::string::npos)
            {
               location.append(host->substr(pos));
            }
         }
      }
      if (subdomain)
         location += '/';
      else
         location += req.target;
      return location;
   }

   void checkResponseHeaders(const TempPendingRequestRow& row, const HttpReply& reply)
   {
      if (row.owner == HttpServer::service ||
          row.prevOwners && std::ranges::contains(*row.prevOwners, HttpServer::service))
      {
         for (const HttpHeader& header : reply.headers)
         {
            if (header.matches("set-cookie"))
            {
               // A chain service may set cookies for its own host only, with
               // one exception: the network-wide cookie that says who to
               // bill. It is no use to an app that sets it: it is honoured
               // only if it holds a session token this node issued, apps
               // never see such tokens, and nothing treats it as the user
               // speaking.
               check(header.value.starts_with("__Host-") ||
                         header.value.starts_with("__Secure-VISITOR=") ||
                         header.value.starts_with("__Secure-ANON="),
                     "Only __Host- cookies are allowed");
            }
         }
      }
   }

   HttpReply error(HttpStatus status, std::string_view msg)
   {
      return {.status      = status,
              .contentType = "text/html",
              .body        = std::vector(msg.begin(), msg.end())};
   }

   HttpReply redirect(HttpStatus status, std::format_string<std::string> fmt, std::string location)
   {
      auto headers = allowCors();
      headers.push_back({"Location", location});
      HttpReply result{
          .status      = status,
          .contentType = "text/html",
          .headers     = std::move(headers),
      };
      std::format_to(std::back_inserter(result.body), fmt,
                     std::format(R"(<a href="{0}">{0}</a>)", location));
      return result;
   }

   // THE SIGN THAT A SIGN-IN TOKEN WAS PASSED OVER (gofractally/psibase#2817)
   //
   // A sign-in token that is no session is passed over, and the request is
   // served as one that came without it. On a node that serves everybody
   // the answer reads like any other, and whoever holds the token would
   // never learn that it has ended. So this service says it, on the
   // answer the request gets anyway, with one header:
   //
   //    WWW-Authenticate: Bearer error="invalid_token"
   //
   // WHO SAYS IT. This service and no other. It asks the transaction
   // service once, when the request comes (identifyUser), keeps the answer
   // with the request's socket, and adds the header last, where the reply
   // is sent: the reply of a chain service (sendReply), of a node-local
   // service (sendLocalReply, sendReply), of an upgrade (accept), and its
   // own. A chain service cannot set the header: the chain's HTTP service
   // refuses a reply that carries it. A node-local service's reply, and
   // what a proxied origin sent, has every challenge of this form taken
   // off before the sign is decided: on an answer of this node a
   // challenge of this form means one thing. The challenge alone goes:
   // what else its header holds is another's to say and stays
   // (takeOffBearerError).
   //
   // NEVER WHERE A CACHE MAY KEEP THE ANSWER. The sign is this request's
   // alone. It is left off an answer that is not new (304), one that
   // carries what a kept copy is checked by (ETag, Last-Modified) or an
   // expiry (Expires), one that speaks to a store between in a header of
   // that store's own (CDN-Cache-Control, Surrogate-Control), and one
   // whose Cache-Control does not say `no-store`. Where an answer has no
   // Cache-Control at all the sign comes with `Cache-Control: no-store`.
   // Where it has several, the rule goes by the last, which is the one
   // that is sent (below).
   //
   // ACROSS ORIGINS. A page of another origin reads only the headers an
   // answer names in Access-Control-Expose-Headers, so the header's name
   // is added there, where the sign is added and nowhere else. That lets
   // nobody read an answer who could not read it before.
   //
   // BESIDE WHAT THE ANSWER CARRIES ALREADY. A challenge of another form
   // stays on the reply (a server behind the proxy that asks for a
   // password; the admin's `Bearer realm="psibase"`). A client is sent
   // ONE value of a header's name: both node programs write a reply's
   // headers one name at a time and keep the last (all but Set-Cookie).
   // So the sign is not one more header of the name, which would take the
   // other challenge's place: it joins the value the client is sent, the
   // last, as one more challenge of its list. The header's name joins the
   // last Access-Control-Expose-Headers in the same way.
   constexpr std::string_view passedOverHeader = "WWW-Authenticate";
   constexpr std::string_view passedOverValue  = "Bearer error=\"invalid_token\"";

   // The characters of a token of a header's grammar (RFC 9110, 5.6.2)
   bool isTokenChar(char ch)
   {
      return (ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') || (ch >= '0' && ch <= '9') ||
             std::string_view{"!#$%&'*+-.^_`|~"}.find(ch) != std::string_view::npos;
   }

   // Where the quoted string that begins at `text[i]` ends: past its
   // closing quote, its escapes stepped over, or the end of the text
   // where it is not closed
   std::size_t pastQuoted(std::string_view text, std::size_t i)
   {
      for (++i; i < text.size() && text[i] != '"'; ++i)
         if (text[i] == '\\' && i + 1 < text.size())
            ++i;
      return i < text.size() ? i + 1 : i;
   }

   // Takes off a `WWW-Authenticate` value every challenge of the scheme
   // Bearer that carries the parameter `error`: the form of the sign.
   // True if there was one. ONLY THAT CHALLENGE GOES: the value is a list
   // of challenges, each a scheme and its parameters, and what else the
   // list holds stays as it came (a server's `Basic realm="up"` beside
   // the sign another node of this kind joined to it). A value that held
   // nothing else is left empty.
   //
   // The value is read as a client reads it that takes the list member
   // by member, the members parted by commas that stand outside quoted
   // strings:
   // - ONLY THE FIRST WORD OF A MEMBER NAMES A SCHEME, and only where no
   //   equals sign follows it. A challenge reaches from there to where
   //   the next scheme is named.
   // - A word before an equals sign, wherever it stands outside a quoted
   //   string and a value, is a parameter of the scheme named last:
   //   `error` there, under Bearer, is the sign's form.
   // - A parameter's value is stepped over whole: a quoted string, or a
   //   bare one as far as the next space or comma. Nothing in it names a
   //   scheme or a parameter (`realm=bearer`, `realm=a/b`,
   //   `realm="error=x"`).
   // - Any other word is what a scheme carries in place of parameters
   //   (`Bearer x`) and changes nothing: the `error` of the next member
   //   is still that scheme's.
   bool takeOffBearerError(std::string& value)
   {
      struct Challenge
      {
         std::size_t start;   // where its scheme's name begins
         bool        bearer;  // the scheme is Bearer
         bool        sign;    // ... and it carries `error`
      };
      std::vector<Challenge> challenges;
      bool                   found   = false;
      bool                   atStart = true;  // nothing of this member has been read
      const std::string_view text    = value;
      std::size_t            i       = 0;
      while (i < text.size())
      {
         if (text[i] == '"')
         {
            i       = pastQuoted(text, i);
            atStart = false;
            continue;
         }
         if (text[i] == ',')
         {
            // The next member of the list
            ++i;
            atStart = true;
            continue;
         }
         if (!isTokenChar(text[i]))
         {
            if (text[i] != ' ' && text[i] != '\t')
               atStart = false;
            ++i;
            continue;
         }
         auto start = i;
         while (i < text.size() && isTokenChar(text[i]))
            ++i;
         auto       word  = text.substr(start, i - start);
         const bool first = atStart;
         atStart          = false;
         auto next        = i;
         while (next < text.size() && (text[next] == ' ' || text[next] == '\t'))
            ++next;
         if (next < text.size() && text[next] == '=')
         {
            // A parameter of the scheme named last
            if (!challenges.empty() && challenges.back().bearer && iequal(word, "error"))
            {
               challenges.back().sign = true;
               found                  = true;
            }
            // Its value is stepped over: a bare one here, a quoted one
            // where the loop begins again.
            i = next + 1;
            while (i < text.size() && (text[i] == ' ' || text[i] == '\t'))
               ++i;
            while (i < text.size() && text[i] != ' ' && text[i] != '\t' && text[i] != ',' &&
                   text[i] != '"')
               ++i;
            continue;
         }
         if (first)
            challenges.push_back({start, iequal(word, "bearer"), false});
      }
      if (!found)
         return false;
      // What stays: what stood before the first challenge, and each
      // challenge that is not of the sign's form, as far as the next
      // begins
      std::string left{text.substr(0, challenges.front().start)};
      for (std::size_t n = 0; n < challenges.size(); ++n)
      {
         if (challenges[n].sign)
            continue;
         auto end = n + 1 < challenges.size() ? challenges[n + 1].start : text.size();
         left += text.substr(challenges[n].start, end - challenges[n].start);
      }
      // (the comma that led to a challenge that is gone)
      while (!left.empty() && (left.back() == ' ' || left.back() == '\t' || left.back() == ','))
         left.pop_back();
      value = std::move(left);
      return true;
   }

   // Whether a comma-separated list (Cache-Control's directives, the names
   // in Access-Control-Expose-Headers) holds `item`, whatever its case.
   // The members are parted by the commas that stand OUTSIDE quoted
   // strings: a member may carry a quoted string with commas of its own
   // (`ext="a, no-store, b"`), and what stands inside one is that
   // member's text and no member. A quoted string that is not closed runs
   // to the end of the list.
   bool listHolds(std::string_view list, std::string_view item)
   {
      std::size_t start = 0;
      while (true)
      {
         auto end = start;
         while (end < list.size() && list[end] != ',')
            end = list[end] == '"' ? pastQuoted(list, end) : end + 1;
         auto entry = list.substr(start, end - start);
         while (!entry.empty() && (entry.front() == ' ' || entry.front() == '\t'))
            entry.remove_prefix(1);
         while (!entry.empty() && (entry.back() == ' ' || entry.back() == '\t'))
            entry.remove_suffix(1);
         if (iequal(entry, item))
            return true;
         if (end >= list.size())
            return false;
         start = end + 1;
      }
   }

   // Whether the sign may go on this answer: the rule for caches, above.
   // Where the answer has several Cache-Control headers the LAST decides:
   // it is the one a client, and a cache on the way, is sent. A
   // `no-store` in an earlier one reaches nobody.
   //
   // A store between the server and the client may go by a header of its
   // own (CDN-Cache-Control, Surrogate-Control) whatever Cache-Control
   // tells the client. What such a header allows is not read: an answer
   // that carries either gets no sign.
   bool notKept(const HttpReply& reply)
   {
      if (reply.status == HttpStatus::notModified)
         return false;
      const HttpHeader* cacheControl = nullptr;
      for (const HttpHeader& header : reply.headers)
      {
         if (header.matches("etag") || header.matches("last-modified") || header.matches("expires"))
            return false;
         if (header.matches("cdn-cache-control") || header.matches("surrogate-control"))
            return false;
         if (header.matches("cache-control"))
            cacheControl = &header;
      }
      return !cacheControl || listHolds(cacheControl->value, "no-store");
   }

   // The last header of a reply that has this name: the one whose value
   // a client is sent. Null where the reply has none.
   HttpHeader* lastNamed(HttpReply& reply, std::string_view name)
   {
      HttpHeader* result = nullptr;
      for (HttpHeader& header : reply.headers)
         if (header.matches(name))
            result = &header;
      return result;
   }

   // Takes off a reply whatever has the sign's form, and puts the sign on
   // it if the request's token was passed over and the answer is one no
   // cache keeps.
   void signPassedOver(HttpReply& reply, bool tokenPassedOver)
   {
      // The challenge goes, and with it a header that held nothing else
      for (auto header = reply.headers.begin(); header != reply.headers.end();)
      {
         if (header->matches(passedOverHeader) && takeOffBearerError(header->value) &&
             header->value.empty())
            header = reply.headers.erase(header);
         else
            ++header;
      }
      if (!tokenPassedOver || !notKept(reply))
         return;
      if (!std::ranges::any_of(reply.headers, [](const HttpHeader& header)
                               { return header.matches("cache-control"); }))
         reply.headers.push_back({"Cache-Control", "no-store"});
      // Beside a challenge that is left on the reply, in the one value
      if (auto* challenge = lastNamed(reply, passedOverHeader))
         challenge->value += ", " + std::string{passedOverValue};
      else
         reply.headers.push_back({std::string{passedOverHeader}, std::string{passedOverValue}});
      if (auto* exposed = lastNamed(reply, "access-control-expose-headers"); !exposed)
         reply.headers.push_back({"Access-Control-Expose-Headers", std::string{passedOverHeader}});
      else if (!listHolds(exposed->value, passedOverHeader))
         exposed->value += ", " + std::string{passedOverHeader};
   }

   // The reply as it is sent, for a reply that another service wrote: what
   // has the sign's form taken off it, the sign put on where it is due.
   // The caller gives the reply up (it is moved in and moved out), so
   // nothing of it is copied here, whatever the size of its body.
   //
   // The callers are the two actions that take a reply by value
   // (sendReply, accept). THAT THEIR PARAMETER IS ITSELF MOVED INTO, AND
   // NOT COPIED, RESTS ON THE SERIALIZATION LIBRARY, which unpacks an
   // action's arguments and makes the call (psio, `invoke_method_pssz`:
   // the arguments are one tuple that is given up to the call, so a
   // parameter taken by value is constructed from an rvalue). That is how
   // the library reads at the commit this tree pins. It was not measured,
   // and nothing here holds the library to it: were the arguments handed
   // over as lvalues, every reply, signed or not, would be copied once,
   // body and all, on its way into the action.
   HttpReply signedReply(HttpReply reply, bool tokenPassedOver)
   {
      signPassedOver(reply, tokenPassedOver);
      return reply;
   }

   // An answer of this service's own. `tokenPassedOver`: what the lookup
   // said of the request; false for an answer given before it is made.
   void sendOwn(std::int32_t sock, HttpReply&& reply, bool tokenPassedOver)
   {
      signPassedOver(reply, tokenPassedOver);
      psibase::socketSend(sock, psio::to_pssz(std::move(reply)));
   }

   void sendNotFound(std::int32_t sock, const HttpRequestRef& req, bool tokenPassedOver)
   {
      sendOwn(sock, error(HttpStatus::notFound, "The resource '" + req.target + "' was not found"),
              tokenPassedOver);
   }

   bool chainIsBooted()
   {
      auto mode   = KvMode::read;
      auto prefix = std::span<const char>();
      auto native = Native::Tables{to<XDb>().open(DbId::native, prefix, mode), mode};
      auto row    = native.open<StatusTable>().get({});
      return row && row->head;
   }

   // Usage metering (gofractally/psibase#2270): a request with a valid
   // login token is charged to the account it names, not to the client's
   // address. Native resolves the address; the token can only be checked
   // here, by the transaction service that issued it. A request without
   // credentials pays nothing for this; one with credentials pays one
   // call. The result is handed to native as a SocketIdentityRow, which
   // native consumes without storing anything.
   //
   // This is done by x-http, the node's own service, and not by
   // http-server, which resolves the user again for the requests it
   // routes: http-server is a chain service, the same on every node, and
   // must not depend on what one node's local services provide.
   //
   // A request with no session (gofractally/psibase#2328, 4.1) stays
   // counted against the client's address, which is what a quota on
   // anonymous use goes by, and is counted as well against the account of
   // the app host it was sent to, which is who pays for it. That costs one
   // write and no call.
   //
   // AN ACCOUNT IS CHARGED ONLY FOR A REQUEST THAT IS SERVED AS THAT
   // ACCOUNT. Whether it will be is decided here, before anything is
   // charged, by the same two readings of the request's headers that the
   // chain's HTTP service serves it by (HttpServerRequest.hpp):
   //
   //  - a cookie on a request that names another origin is not the user
   //    speaking (sessionUser): the service is told nobody asks;
   //  - a request that a page of another app's host makes of a chain
   //    host is answered 403 (betweenHosts), whatever it carries.
   //
   // Such a request is one with no session, and is counted as that: the
   // address and the host asked, as above.
   //
   // `chainHost`: the request is for the chain's HTTP service to answer,
   // or for x-proxy, which asks a chain server by the same readings (the
   // second reading is theirs; a host any other node-local service answers
   // is not held to it).
   //
   // `nodeHost`: the host is that of one of the node's own services (the
   // account the host names is node-local code). Those services serve by a
   // first reading that asks one thing more (nodeSessionUser): a cookie is
   // nobody there also on a request that names no origin and that the
   // browser labels as caused by a page of another host. So that is the
   // reading the request is charged by at such a host. At every other host
   // it is sessionUser: an app's host has to take the cookie on those
   // requests, and serves them as the account.
   //
   // WHAT IT ANSWERS: whether the request carried a sign-in token that was
   // passed over, for the sign on its reply (signPassedOver). The same one
   // call says it (`lookupSession`), so a request that carries no
   // credential still costs none. A bearer was attached by the caller and
   // is spoken of wherever the request comes from. A cookie on a request
   // that names another origin is not the visitor speaking (the first
   // reading above), and is not spoken of: the answer would tell the
   // asking page that this browser was signed in here.
   bool identifyUser(std::int32_t          sock,
                     const HttpRequestRef& req,
                     std::string_view      rootHost,
                     AccountNumber         host,
                     bool                  chainHost,
                     bool                  nodeHost)
   {
      // A browser that is not signed in carries the node's id for it
      // (`__Secure-ANON`): its requests are counted against that visitor
      // too, which costs the same one call as a session does.
      std::optional<AccountNumber> user;
      std::string                  visitor;
      bool                         tokenPassedOver = false;
      if ((req.getHeader("authorization") || !req.getCookie("__Host-SESSION").empty() ||
           !req.getCookie("__Secure-ANON").empty()) &&
          chainIsBooted())
      {
         HttpRequest credentials{.host        = req.host,
                                 .method      = req.method,
                                 .target      = req.target,
                                 .contentType = req.contentType,
                                 .headers     = req.headers};
         auto        found   = to<RTransact>().lookupSession(std::move(credentials));
         auto&       session = found.session;
         user = nodeHost
                    ? SystemService::http_detail::nodeSessionUser(session.user, session.bearer, req)
                    : SystemService::http_detail::sessionUser(session.user, session.bearer, req);
         visitor = std::move(session.anon);
         // (a cookie is spoken of where it speaks by the rule of every
         // host, sessionSpeaks. The node rule above says who is charged; it
         // changes nothing of what is answered, the sign neither.)
         tokenPassedOver =
             found.bearerPassedOver ||
             (found.cookiePassedOver && SystemService::http_detail::sessionSpeaks(false, req));
      }
      if (user && chainHost &&
          SystemService::http_detail::betweenHosts(req, rootHost, host).refused)
         user.reset();
      if (user)
      {
         Native::sessionDirect(KvMode::readWrite)
             .open<SocketIdentityTable>()
             .put(SocketIdentityRow{sock, *user, AccountNumber{}, {}});
      }
      else if (host != AccountNumber{} || !visitor.empty())
      {
         Native::sessionDirect(KvMode::readWrite)
             .open<SocketIdentityTable>()
             .put(SocketIdentityRow{sock, AccountNumber{}, host, std::move(visitor)});
      }
      return tokenPassedOver;
   }

   // WHETHER VISITORS MUST SIGN IN (the node's identity gate), for every
   // place that asks: the request path (serve), a query over the events
   // socket (query), x-events (identityRequired) and the admin's own route
   // (GET /identity_gate). What an admin set is what counts: the row. A
   // node on which no admin has set it requires it, unless it is a test
   // node (x-admin's word, XAdmin::isTestNode: a node started with
   // --insecure-test-mode, by the same fact that makes its socket an
   // admin, or a chain in the tester, which listens to nobody), which
   // does not. So a node that boots a chain and a node that joins
   // one both answer nobody who is signed in to nothing until an admin
   // says otherwise.
   //
   // x-admin is asked outside the section, and only where there is no row.
   bool identityGate()
   {
      std::optional<IdentityGateRow> row;
      PSIBASE_SUBJECTIVE_TX
      {
         row = XHttp{}.open<IdentityGateTable>().get({});
      }
      if (row)
         return row->required;
      return !to<XAdmin>().isTestNode();
   }
}  // namespace

#ifndef PSIBASE_GENERATE_SCHEMA

// The entries the node calls by name take their arguments as `called`
// does: placed through psibase_alloc, given back when the entry returns.
extern "C" [[clang::export_name("recv")]] void recv(const char* argsPtr, std::uint32_t argsLen)
{
   psibase::EntryArguments given{argsPtr, argsLen};
   psibase::internal::receiver = XHttp::service;

   using Args = std::tuple<std::int32_t, std::vector<char>, std::uint32_t>;
   std::span<const char> args = given.bytes();
   check(psio::validate_pssz<Args>(args).ok(), "invalid arguments of recv");
   auto [socket, data, flags] = psio::pssz_view<Args>(args);
   // Forwards the arguments as they are, to another service
   auto forward = [args](AccountNumber service, MethodNumber method)
   {
      psibase::callIgnoringResult(XHttp::service, service, method, args);
   };
   // if this is a response to an HTTP request, send it to the owner
   auto                              requests = XHttp{}.open<ResponseHandlerTable>();
   std::optional<ResponseHandlerRow> row;
   bool                              accepted;
   PSIBASE_SUBJECTIVE_TX
   {
      row = requests.get(socket);
      if (row)
      {
         if (row->type == SocketType::http)
         {
            requests.remove(*row);
            check(socketSetFlags(socket, SocketFlags::autoClose | SocketFlags::notifyClose,
                                 SocketFlags::autoClose) == 0,
                  "Failed to set auto-close");
         }
         else if (row->type == SocketType::handshake)
         {
            auto sockets = Native::session(KvMode::read).open<SocketTable>();
            auto info    = sockets.get(socket);
            check(info.has_value(), "Missing SocketInfo for " + std::to_string(socket));
            accepted = std::holds_alternative<WebSocketInfo>(info->info);
            if (accepted)
            {
               row->type = SocketType::websocket;
               requests.put(*row);
               row->type = SocketType::handshake;
            }
            else
            {
               requests.remove(*row);
               check(socketSetFlags(socket, SocketFlags::autoClose | SocketFlags::notifyClose,
                                    SocketFlags::autoClose) == 0,
                     "Failed to set auto-close");
            }
         }
      }
   }

   // The data of an HTTP socket is a packed HttpReply
   auto replyView = [&]
   {
      std::span<const char> reply = data;
      check(psio::validate_pssz<psibase::HttpReply>(reply).ok(), "invalid HttpReply");
      return psio::pssz_view<psibase::HttpReply>(reply);
   };

   if (row)
   {
      if (row->type == SocketType::http)
      {
         call(Action{.sender  = XHttp::service,
                     .service = row->service,
                     .method  = row->method,
                     .rawData = psio::to_pssz(std::tuple(socket, replyView()))});
      }
      else if (row->type == SocketType::handshake)
      {
         call(Action{.sender  = XHttp::service,
                     .service = row->service,
                     .method  = accepted ? row->method : row->err,
                     .rawData = psio::to_pssz(std::tuple(socket, std::optional(replyView())))});
      }
      else
      {
         forward(row->service, row->method);

         // It's safe to access this, because we still hold a closeLock
         check(socketSetFlags(socket, SocketFlags::recv, SocketFlags::recv) == 0,
               "Next recv failed");
      }
      return;
   }

   forward(HttpServer::service, MethodNumber{"recv"});
}

extern "C" [[clang::export_name("close")]] void closeSocket(const char*   argsPtr,
                                                            std::uint32_t argsLen)
{
   psibase::EntryArguments given{argsPtr, argsLen};
   psibase::internal::receiver = XHttp::service;

   std::span<const char> args = given.bytes();
   check(psio::validate_pssz<std::tuple<std::int32_t>>(args).ok(), "invalid arguments of close");
   auto [socket] = psio::pssz_view<std::tuple<std::int32_t>>(args);
   // if this is a response to an HTTP request, send it to the owner
   auto requests = XHttp{}.open<ResponseHandlerTable>();
   auto row      = requests.get(socket);

   if (row)
   {
      // The error callback of a request or handshake takes the reply, if
      // there is one, and declares maxDynamicData(0xffffffff): 4-byte
      // offsets, which (socket, no reply) has here. The close callback of
      // a websocket takes the socket alone, without a cap: 1-byte offsets.
      // The two argument lists are different encodings.
      call(Action{.sender  = XHttp::service,
                  .service = row->service,
                  .method  = row->err,
                  .rawData = row->type == SocketType::websocket
                                 ? psio::to_pssz(std::tuple(socket))
                                 : psio::to_pssz(std::tuple(
                                       socket, std::optional<psibase::HttpReply>{}))});

      PSIBASE_SUBJECTIVE_TX
      {
         requests.remove(*row);
      }
      return;
   }

   psibase::callIgnoringResult(XHttp::service, HttpServer::service, MethodNumber{"close"}, args);
}

#endif

namespace
{
   // Has the node close `socket`, which is `sender`'s, when this run has
   // ended. The one body of the two ways a service closes a socket:
   // `asyncClose`, and a `send` of the close frame's payload.
   void closeSocketOf(AccountNumber sender, std::int32_t socket)
   {
      auto requests = XHttp::Session{}.open<ResponseHandlerTable>();
      PSIBASE_SUBJECTIVE_TX
      {
         auto row = requests.get(socket);
         if (!row || row->service != sender)
            abortMessage(sender.str() + " cannot close socket " + std::to_string(socket));
         auto flags = SocketFlags::autoClose | SocketFlags::notifyClose;
         // Ignore errors. This can fail if the socket is already closing.
         socketSetFlags(socket, flags, flags);
      }
   }
}  // namespace

void XHttp::send(std::int32_t socket, psio::pssz_view<std::vector<char>> data, std::uint32_t flags)
{
   if (socket == producer_multicast)
   {
      check(getSender() == HttpServer::service, "Wrong sender");
   }
   else
   {
      auto requests = XHttp{}.open<ResponseHandlerTable>();
      auto row      = requests.get(socket);
      if (!row || row->service != getSender() || row->type != SocketType::websocket)
         abortMessage("Wrong sender");
   }
   check(psibase::socketSend(socket, data, flags) == 0, "socketSend failed");
   // The payload of the socket's close frame (WebSocket.hpp) is given by
   // the call that closes the socket: the node has taken the payload, and
   // the socket is closed as `asyncClose` closes one. A caller cannot give
   // the one and forget the other.
   if (flags == WebSocketFlags::close)
      closeSocketOf(getSender(), socket);
}

std::int32_t XHttp::sendRequest(HttpRequest                   request,
                                std::optional<TLSInfo>        tls,
                                std::optional<SocketEndpoint> endpoint)
{
   auto sender    = getSender();
   auto codeTable = Native::subjective(KvMode::read).open<CodeTable>();
   if (!codeTable.get(sender))
      abortMessage("Only local services can use sendRequest");
   auto requests = Temporary{}.open<TempResponseHandlerTable>();
   auto sock     = socketOpen(request, tls, endpoint);
   check(sock >= 0, "Failed to open socket");
   PSIBASE_SUBJECTIVE_TX
   {
      requests.put({sock, SocketType::http, sender});
   }
   return sock;
}

std::int32_t XHttp::websocket(HttpRequest                   request,
                              std::optional<TLSInfo>        tls,
                              std::optional<SocketEndpoint> endpoint)
{
   auto sender    = getSender();
   auto codeTable = Native::subjective(KvMode::read).open<CodeTable>();
   if (!request.getHeader("connection"))
   {
      request.headers.push_back({"Connection", "Upgrade"});
   }
   if (!request.getHeader("upgrade"))
   {
      request.headers.push_back({"Upgrade", "websocket"});
   }
   if (!request.getHeader("Sec-WebSocket-Key"))
   {
      request.headers.push_back({"Sec-WebSocket-Key", randomWebSocketKey()});
   }
   if (!request.getHeader("Sec-WebSocket-Version"))
   {
      request.headers.push_back({"Sec-WebSocket-Version", "13"});
   }
   if (!codeTable.get(sender))
      abortMessage("Only local services can use sendRequest");
   auto requests = Temporary{}.open<TempResponseHandlerTable>();
   auto sock     = socketOpen(request, tls, endpoint);
   check(sock >= 0, "Failed to open socket");
   PSIBASE_SUBJECTIVE_TX
   {
      requests.put({sock, SocketType::handshake, sender});
   }
   return sock;
}

void XHttp::autoClose(std::int32_t socket, bool value)
{
   auto sender = getSender();
   PSIBASE_SUBJECTIVE_TX
   {
      // A request that closes automatically is in the temporary table, any
      // other in the session table. The temporary row may also hold
      // prevOwners, which is dropped when the request moves; what the
      // lookup said of the request's token goes with it both ways, for
      // the reply that is sent later. (The two row types are read as
      // themselves.)
      auto requests = Session{}.open<HeldRequestTable>();
      auto owned    = Temporary{}.open<TempPendingRequestTable>();
      auto denied   = [&]
      {
         abortMessage(sender.str() + " cannot send a response on socket " +
                      std::to_string(socket));
      };
      if (value)
      {
         if (auto row = requests.get(socket); row && row->owner == sender)
         {
            requests.remove(*row);
            owned.put({.socket          = row->socket,
                       .owner           = row->owner,
                       .tokenPassedOver = row->tokenPassedOver});
         }
         else if (auto row = owned.get(socket); !row || row->owner != sender)
            denied();
      }
      else
      {
         if (auto row = owned.get(socket); row && row->owner == sender)
         {
            owned.remove(*row);
            requests.put({.socket          = row->socket,
                          .owner           = row->owner,
                          .tokenPassedOver = row->tokenPassedOver});
         }
         else if (auto row = requests.get(socket); !row || row->owner != sender)
            denied();
      }
      auto mask = SocketFlags::autoClose | SocketFlags::lockClose;
      check(socketSetFlags(socket, mask, value ? mask : SocketFlags{}) == 0,
            "Failed to change auto-close");
   }
}

void XHttp::asyncClose(std::int32_t socket)
{
   closeSocketOf(getSender(), socket);
}

namespace
{
   // Sends a node-local service's reply. A reply that carries the send-file
   // header has no body of its own: the header lists stretches of the
   // service's files in the node's file store (Rpc.hpp, HttpFilesReply),
   // and the node sends those bytes itself, in order, as one body. Only
   // replies of local services come through here; a chain service cannot
   // ask for a file. The header is taken off: it never reaches a client
   // (a reply that carries it twice is refused).
   //
   // The header is refused, never repaired or cut down, unless it is
   // exactly "<name>;<offset>;<length>" once or more, separated by commas,
   // at most maxFileStretches times. A name is one or more characters, none
   // of them a comma, a semicolon or a control character: so no name can
   // be read as two stretches or as part of the next, whatever a service
   // calls its files. Whether a file exists, is the service's and is long
   // enough is the node's check, made for every stretch before a byte goes.
   //
   // `tokenPassedOver`: what the lookup said of the request (signPassedOver).
   void sendLocalReply(std::int32_t  sock,
                       AccountNumber service,
                       HttpReply&&   reply,
                       bool          tokenPassedOver)
   {
      signPassedOver(reply, tokenPassedOver);
      auto pos = std::ranges::find_if(reply.headers,
                                      [](const HttpHeader& h) { return h.matches(sendFileHeader); });
      if (pos == reply.headers.end())
      {
         psibase::socketSend(sock, psio::to_pssz(std::move(reply)));
         return;
      }
      const char* malformed = "malformed send-file header";
      // One list or none: a second header would be a second list, and
      // passing it on would send the header to the client.
      check(std::ranges::count_if(reply.headers, [](const HttpHeader& h)
                                  { return h.matches(sendFileHeader); }) == 1,
            malformed);
      auto        number    = [&](std::string_view text)
      {
         std::uint64_t result = 0;
         check(!text.empty() && text.size() <= 19, malformed);
         for (char ch : text)
         {
            check(ch >= '0' && ch <= '9', malformed);
            result = result * 10 + static_cast<std::uint64_t>(ch - '0');
         }
         return result;
      };
      HttpFilesReply   files{.service = service};
      std::string_view rest = pos->value;
      while (true)
      {
         check(files.stretches.size() < maxFileStretches, "too many stretches in send-file header");
         auto comma = rest.find(',');
         auto item  = rest.substr(0, comma);
         auto first = item.find(';');
         auto second = first == std::string_view::npos ? first : item.find(';', first + 1);
         check(second != std::string_view::npos &&
                   item.find(';', second + 1) == std::string_view::npos,
               malformed);
         auto name = item.substr(0, first);
         check(!name.empty(), malformed);
         for (char ch : name)
            check(static_cast<unsigned char>(ch) >= 0x20 && ch != 0x7f, malformed);
         files.stretches.push_back({.file   = std::string{name},
                                    .offset = number(item.substr(first + 1, second - first - 1)),
                                    .length = number(item.substr(second + 1))});
         if (comma == std::string_view::npos)
            break;
         rest.remove_prefix(comma + 1);
      }
      reply.headers.erase(pos);
      reply.body.clear();
      files.reply = std::move(reply);
      psibase::socketSend(sock, psio::to_pssz(std::move(files)), sendFilesFlag);
   }
}  // namespace

void XHttp::sendReply(std::int32_t socket, HttpReply result)
{
   auto sender          = getSender();
   auto owned           = Temporary{}.open<TempPendingRequestTable>();
   bool tokenPassedOver = false;
   if (auto row = owned.get(socket))
   {
      if (row->owner != sender)
      {
         abortMessage(sender.str() + " cannot send a response on socket " + std::to_string(socket));
      }
      checkResponseHeaders(*row, result);
      tokenPassedOver = row->tokenPassedOver.value_or(false);
      owned.remove(*row);
   }
   else
   {
      abortMessage("Must set autoClose before sending a response");
   }
   check(socketSend(socket, psio::to_pssz(signedReply(std::move(result), tokenPassedOver))) == 0,
         "socketSend failed");
   PSIBASE_SUBJECTIVE_TX
   {
      check(socketSetFlags(socket, SocketFlags::lockClose, SocketFlags{}) == 0,
            "Failed to set auto-close");
   }
}

void XHttp::giveSocket(std::int32_t socket, AccountNumber service, bool local)
{
   auto sender = getSender();
   auto owned  = Temporary{}.open<TempPendingRequestTable>();

   auto row = owned.get(socket);
   if (!row || row->owner != sender)
      abortMessage(std::format("{} does not own socket {}", sender.str(), socket));
   if (!row->prevOwners)
      row->prevOwners.emplace();
   row->prevOwners->push_back(sender);
   if (std::ranges::contains(*row->prevOwners, service))
      abortMessage("recursive transfer of socket");

   // If service is a chain service, the response will be
   // routed through http-server
   if (!local)
   {
      row->owner = HttpServer::service;
      owned.put(*row);
      to<HttpServer>().giveSocket(socket, service);
   }
   else
   {
      row->owner = service;
      owned.put(*row);
   }
}

bool XHttp::takeSocket(std::int32_t socket, bool local)
{
   auto sender = getSender();
   auto owned  = Temporary{}.open<TempPendingRequestTable>();
   auto row    = owned.get(socket);

   if (!row || !row->prevOwners)
      return false;

   auto pos = std::ranges::find(*row->prevOwners, sender);
   if (pos == row->prevOwners->end())
      return false;

   if (local)
   {
      if (!to<HttpServer>().takeSocket(socket))
         abortMessage("http-server::takeSocket failed");
   }

   row->prevOwners->erase(pos, row->prevOwners->end());
   if (row->prevOwners->empty())
      row->prevOwners.reset();
   row->owner = sender;
   owned.put(*row);
   return true;
}

void XHttp::accept(std::int32_t socket, psibase::HttpReply reply)
{
   auto sender          = getSender();
   auto owned           = Temporary{}.open<TempPendingRequestTable>();
   auto handlers        = Temporary{}.open<TempResponseHandlerTable>();
   bool tokenPassedOver = false;

   if (auto row = owned.get(socket))
   {
      if (row->owner != sender)
      {
         abortMessage(sender.str() + " cannot send a response on socket " + std::to_string(socket));
      }
      checkResponseHeaders(*row, reply);
      tokenPassedOver = row->tokenPassedOver.value_or(false);
      owned.remove(*row);
   }
   else
   {
      abortMessage("Must set autoClose before sending a response");
   }

   PSIBASE_SUBJECTIVE_TX
   {
      handlers.put({.socket = socket, .type = SocketType::websocket, .service = sender});
   }
   // (the handshake's reply is an answer like any other: a client that
   // reads its headers is told there)
   socketSend(socket, psio::to_pssz(signedReply(std::move(reply), tokenPassedOver)));
}

void XHttp::setCallback(std::int32_t          socket,
                        psibase::MethodNumber callback,
                        psibase::MethodNumber err)
{
   auto sender   = getSender();
   auto requests = Session{}.open<ResponseHandlerTable>();
   PSIBASE_SUBJECTIVE_TX
   {
      auto row = requests.get(socket);
      if (row)
      {
         check(socketSetFlags(socket, SocketFlags::recv, SocketFlags::recv) == 0,
               "Failed to start recv");
      }
      else
      {
         auto temp = Temporary{}.open<TempResponseHandlerTable>();
         if (auto tempRow = temp.get(socket))
         {
            row = {tempRow->socket, tempRow->type, tempRow->service, callback, err};
            temp.remove(*tempRow);
            check(socketSetFlags(socket,
                                 SocketFlags::autoClose | SocketFlags::notifyClose |
                                     SocketFlags::lockClose | SocketFlags::recv,
                                 SocketFlags::notifyClose | SocketFlags::recv) == 0,
                  "Failed to disable auto-close");
         }
      }
      if (!row || row->service != sender)
         abortMessage(sender.str() + " does not own socket " + std::to_string(socket));
      row->method = callback;
      row->err    = err;
      requests.put(*row);
   }
}

void XHttp::log(LogMessage::Severity severity, std::string msg)
{
   socketSend(SocketRow::log,
              psio::to_pssz(LogMessage{
                  .message = std::move(msg), .severity = severity, .service = getSender()}));
}

std::optional<HttpReply> XHttp::query(HttpRequest request)
{
   check(getSender() == AccountNumber{"x-events"}, "Wrong sender");
   // Nothing a client sent stands in for this service's own word
   std::erase_if(request.headers,
                 [](const auto& header)
                 {
                    return header.matches(XHttp::gateHeader) ||
                           header.matches(XHttp::localBypassHeader);
                 });
   if (identityGate())
      request.headers.push_back({XHttp::gateHeader, "1"});
   // The chain's HTTP service asks this one for the root host while it
   // answers
   return recurse().to<HttpServer>().query(std::move(request));
}

std::optional<HttpReply> XHttp::hostsRefusal(HttpRequest request, AccountNumber target)
{
   check(getSender() == AccountNumber{"x-events"}, "Wrong sender");
   // Passed on as it comes: the rule is the chain's HTTP service's, which
   // asks this one for the root host while it answers
   return recurse().to<HttpServer>().hostsRefusal(std::move(request), target);
}

bool XHttp::identityRequired()
{
   // x-events, for its socket; x-proxy, for a chain host that is routed
   // through it: neither is a request the chain's HTTP service sees.
   auto sender = getSender();
   check(sender == AccountNumber{"x-events"} || sender == AccountNumber{"x-proxy"}, "Wrong sender");
   return identityGate();
}

std::string XHttp::rootHost(psio::pssz_view<std::string> host)
{
   return std::string(getRootHost(host));
}

void XHttp::startSession()
{
   check(getSender() == AccountNumber{}, "Wrong sender");
   recurse().to<XAdmin>().startSession();
}

bool XHttp::isSecure(int32_t socket)
{
   auto sender   = getSender();
   auto receiver = getReceiver();

   auto ownedBySender = [&](auto table, auto field)
   {
      if (auto row = table.get(socket))
         return (*row).*field == sender;
      return false;
   };

   // Lookups only, so no section. The rows need not be read as of one
   // moment: a socket's row in the socket table does not change while the
   // socket is open, and its place in the four tables is changed only on
   // behalf of its owner, which is the caller.
   auto session = Session{receiver, KvMode::read};
   auto temp    = Temporary{receiver, KvMode::read};
   if (!ownedBySender(session.open<HeldRequestTable>(), &HeldRequestRow::owner) &&
       !ownedBySender(temp.open<TempPendingRequestTable>(), &TempPendingRequestRow::owner) &&
       !ownedBySender(session.open<ResponseHandlerTable>(), &ResponseHandlerRow::service) &&
       !ownedBySender(temp.open<TempResponseHandlerTable>(), &TempResponseHandlerRow::service))
      abortMessage(sender.str() + " does not own socket " + std::to_string(socket));

   auto socketRow = Native::session(KvMode::read).open<SocketTable>().get(socket);

   return hasTls(socketRow.value().info);
}

auto XHttp::serveSys(HttpRequest request, std::optional<std::int32_t> socket)
    -> std::optional<HttpReply>
{
   check(getSender() == XHttp::service, "Wrong sender");

   // Deciding that a caller is not a local administrator asks the chain who
   // they are, and the chain's services ask this one for the root host: the
   // check comes back into x-http, so it is made as a recursive call. Without
   // that a refused request ended in "Cannot reenter service" (a 500, with
   // nothing done) instead of the 401.
   // The admin page's preflight for this host's routes (/register_server,
   // /unregister_server, /identity_gate, /transport_policy) is answered
   // before the check: see adminPreflight. Any other OPTIONS request goes
   // on as before.
   if (request.method == "OPTIONS")
   {
      auto preflight = adminPreflight(request, "GET, POST, PUT, OPTIONS");
      if (!preflight.headers.empty())
         return preflight;
   }

   if (auto reply = recurse().to<XAdmin>().checkAuth(request, socket))
      return reply;

   if (request.method == "OPTIONS")
      return HttpReply{.headers = allowCors(request, {XAdmin::service, AccountNumber{"x-proxy"}})};

   auto target = request.path();
   if (target == "/register_server")
   {
      if (request.method != "POST")
         return HttpReply::methodNotAllowed(request);

      if (request.contentType != "application/json")
         return error(HttpStatus::unsupportedMediaType, "Content-Type must be application/json");

      auto body = psio::from_ijson<RegisteredServiceRow>(request.body);
      // x-admin is the server of its own host, and stays it (see
      // /unregister_server)
      if (body.service == XAdmin::service && body.server != XAdmin::service)
         return error(HttpStatus::forbidden, "x-admin is the server of its own host");
      PSIBASE_SUBJECTIVE_TX
      {
         open<RegServTable>().put(body);
      }
      return HttpReply{.headers = allowCors(request, {XAdmin::service, AccountNumber{"x-proxy"}})};
   }

   if (target == "/identity_gate")
   {
      auto headers = allowCors(request, {XAdmin::service});
      if (request.method == "PUT")
      {
         if (request.contentType != "application/json")
            return error(HttpStatus::unsupportedMediaType,
                         "Content-Type must be application/json");
         auto body = psio::from_ijson<IdentityGateRow>(request.body);
         PSIBASE_SUBJECTIVE_TX
         {
            open<IdentityGateTable>().put(body);
         }
         return HttpReply{.headers = std::move(headers)};
      }
      if (request.method != "GET")
         return HttpReply::methodNotAllowed(request);
      // What the node goes by now: the row an admin wrote, or, with none,
      // what a node of its kind does (identityGate)
      IdentityGateRow row{.required = identityGate()};
      HttpReply       reply{.contentType = "application/json", .headers = std::move(headers)};
      psio::to_ijson(row, reply.body);
      return reply;
   }

   if (target == "/transport_policy")
   {
      auto headers = allowCors(request, {XAdmin::service});
      if (request.method == "PUT")
      {
         if (request.contentType != "application/json")
            return error(HttpStatus::unsupportedMediaType,
                         "Content-Type must be application/json");
         auto body = psio::from_ijson<TransportPolicyRow>(request.body);
         PSIBASE_SUBJECTIVE_TX
         {
            open<TransportPolicyTable>().put(body);
         }
         return HttpReply{.headers = std::move(headers)};
      }
      if (request.method != "GET")
         return HttpReply::methodNotAllowed(request);
      TransportPolicyRow row;
      PSIBASE_SUBJECTIVE_TX
      {
         row = open<TransportPolicyTable>().get({}).value_or(TransportPolicyRow{});
      }
      HttpReply reply{.contentType = "application/json", .headers = std::move(headers)};
      psio::to_ijson(row, reply.body);
      return reply;
   }

   if (target == "/unregister_server")
   {
      if (request.method != "POST")
         return HttpReply::methodNotAllowed(request);

      if (request.contentType != "application/json")
         return error(HttpStatus::unsupportedMediaType, "Content-Type must be application/json");

      auto service = psio::from_ijson<AccountNumber>(request.body);
      // X-ADMIN'S SERVER IS NOT TAKEN AWAY, by an admin either. What is
      // under /native/ on its host is answered by the node itself once
      // x-admin has been asked and has let the request through; x-admin is
      // asked because it is the server registered for its host. Without
      // that row nobody is asked.
      if (service == XAdmin::service)
         return error(HttpStatus::forbidden, "x-admin is the server of its own host");
      PSIBASE_SUBJECTIVE_TX
      {
         auto serverTable = open<RegServTable>();
         if (!serverTable.get(service))
            return error(HttpStatus::notFound, "Service is not registered");
         serverTable.erase(service);
      }
      return HttpReply{.headers = allowCors(request, {XAdmin::service, AccountNumber{"x-proxy"}})};
   }

   return {};
}

#ifndef PSIBASE_GENERATE_SCHEMA

namespace
{
   // True when a request must be refused because it did not come over TLS.
   //
   // A request is acceptable when any of these holds:
   // - the connection is TLS;
   // - a proxy says the client used https (X-Forwarded-Proto / Forwarded);
   // - a proxy forwarded it without saying which: the node cannot tell, and
   //   refusing would lock out a correctly secured site whose proxy omits
   //   the header, so the proxy is trusted to enforce https itself;
   // - it came over the node's UNIX socket, which is no network;
   // - the node's host is a localhost name, where browsers treat plain http
   //   as a secure context.
   bool insecureTransport(std::int32_t sock, const HttpRequestRef& req, std::string_view rootHost)
   {
      bool required = true;
      PSIBASE_SUBJECTIVE_TX
      {
         required = XHttp{}
                        .open<TransportPolicyTable>()
                        .get({})
                        .value_or(TransportPolicyRow{})
                        .requireHttps;
      }
      if (!required)
         return false;
      // Read directly: isSecure() is for services that own the socket, and
      // nobody owns it yet.
      bool unixSocket = false;
      {
         std::optional<SocketRow> row;
         PSIBASE_SUBJECTIVE_TX
         {
            row = Native::session(KvMode::read).open<SocketTable>().get(sock);
         }
         if (row && hasTls(row->info))
            return false;
         // The node's UNIX socket is no network: nothing travels over it
         // that TLS would protect, unless a proxy says below that its own
         // client came without it. (Who may ask what over the socket is
         // another question, and x-admin's.)
         if (row && std::holds_alternative<HttpSocketInfo>(row->info))
         {
            const auto& info = std::get<HttpSocketInfo>(row->info);
            unixSocket = info.endpoint && std::holds_alternative<LocalEndpoint>(*info.endpoint);
         }
      }

      auto bare = rootHost.substr(0, rootHost.find(':'));
      if (bare == "localhost" || bare.ends_with(".localhost"))
         return false;

      // WHAT A PROXY SAYS OF ITS OWN CLIENT IS HEARD ON THE UNIX SOCKET
      // ONLY: that is where a proxy that serves TLS for the node connects.
      // On a connection to a port the same headers are whatever a client
      // wrote (a node listens on a port with TLS, which is answered above).
      if (!unixSocket)
         return true;

      for (const auto& header : req.headers)
      {
         if (header.matches("x-forwarded-proto"))
            return !iequal(header.value, "https");
         if (header.matches("forwarded"))
         {
            std::string lower;
            for (char c : header.value)
               lower += static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
            if (lower.find("proto=https") != std::string::npos)
               return false;
            if (lower.find("proto=http") != std::string::npos)
               return true;
         }
      }

      // The UNIX socket itself, or a proxy on it that does not say: nothing
      // travels over it that TLS would protect.
      return false;
   }
}  // namespace

extern "C" [[clang::export_name("serve")]] void serve(const char* argsPtr, std::uint32_t argsLen)
{
   psibase::EntryArguments given{argsPtr, argsLen};
   psibase::internal::receiver = XHttp::service;

   auto [sock, req] = psio::from_pssz<std::tuple<std::int32_t, HttpRequestRef>>(given.bytes());

   auto owned    = Temporary{getReceiver(), KvMode::readWrite}.open<TempPendingRequestTable>();
   auto rootHost = getRootHost(req.host);

   // (the two answers below are given before anybody is asked whose the
   // request is: they say nothing of a token)
   if (rootHost.empty())
   {
      sendNotFound(sock, req, false);
      return;
   }

   if (insecureTransport(sock, req, rootHost))
   {
      // The redirect goes to the default https port: the request's host
      // carries no port, and the node cannot know where a proxy listens.
      bool canRedirect = req.method == "GET" || req.method == "HEAD";
      auto reply = canRedirect
                       ? redirect(HttpStatus::permanentRedirect,
                                  R"(<html><body>This server requires a secure connection: {}</body></html>)",
                                  "https://" + req.host + req.target)
                       : error(HttpStatus::forbidden,
                               "<html><body>This server requires a secure (https) "
                               "connection.</body></html>");
      psibase::socketSend(sock, psio::to_pssz(std::move(reply)));
      return;
   }

   auto service = XHttp::getService(req.host, rootHost);

   // Who answers a request to this host: a node-local service, or the
   // chain's HTTP service. Read before the request is charged to anybody,
   // because which requests an account is charged for depends on it
   // (identifyUser).
   auto                                codeTable = Native::subjective(KvMode::read).open<CodeTable>();
   std::optional<RegisteredServiceRow> server;
   std::optional<CodeRow>              code;
   if (service != AccountNumber{})
   {
      auto serverTable = XHttp{}.open<RegServTable>();
      // Two lookups on every request, without a section (which would
      // wait for every writer). The rows are written by different
      // requests (register_server; the installation of a service) and
      // need not be read as of one moment.
      server = serverTable.get(service);
      code   = codeTable.get(service);
      // Required for bootstrapping
      if (!server && service == XHttp::service)
         server = {service, service};
   }
   bool chainHost = service != AccountNumber{} &&
                    (server ? server->server == AccountNumber{"x-proxy"} && service != server->server
                            : !(code && !(code->flags & CodeRow::isReplacement)));
   // A host of the node's own services: the account it names is node-local
   // code, and no request to it is passed on to the chain's HTTP service.
   // (Not an app's host that a node-local server is registered for.)
   bool nodeHost = !chainHost && code && !(code->flags & CodeRow::isReplacement);

   // (from here on every answer says so if the request's sign-in token
   // was passed over: signPassedOver)
   const bool tokenPassedOver = identifyUser(sock, req, rootHost, service, chainHost, nodeHost);
   const std::optional<bool> passedOver = tokenPassedOver ? std::optional{true} : std::nullopt;

   if (service != AccountNumber{})
   {
      std::optional<HttpReply> reply;
      // The local service whose reply this is: a reply may ask for one of
      // that service's own files to be sent as its body.
      AccountNumber replier;

      // Handle registered servers
      if (server)
      {
         auto service =
             (req.target.starts_with(XHttp::commonPrefix) ? XHttp::commonService : server->server);
         owned.put({.socket = sock, .owner = service, .tokenPassedOver = passedOver});
         replier = service;
         reply = psibase::Actor<ServerInterface>(XHttp::service, service)
                     .serveSys(req, std::optional{sock}, std::nullopt);
         if (!owned.get(sock))
            return;
      }
      // Local services try x-sites
      if (!reply && code && !(code->flags & CodeRow::isReplacement))
      {
         if (service == XAdmin::service && std::string_view{req.target}.starts_with("/native/"))
         {
            return;
         }
         code = codeTable.get(XSites::service);
         if (code)
         {
            owned.put({.socket = sock, .owner = XSites::service, .tokenPassedOver = passedOver});
            replier = XSites::service;
            reply = psibase::Actor<ServerInterface>(XHttp::service, XSites::service)
                        .serveSys(req, std::optional{sock}, std::nullopt);

            if (!owned.get(sock))
               return;
         }

         if (!reply)
         {
            sendNotFound(sock, req, tokenPassedOver);
            return;
         }
      }
      if (reply)
      {
         sendLocalReply(sock, replier, std::move(*reply), tokenPassedOver);
         return;
      }
   }
   else if (rootHost != req.host)
   {
      if (!rootHost.empty())
      {
         std::string location = getUrl(req, sock, rootHost);
         auto reply = redirect(HttpStatus::found,
                               R"(<html><body>This psibase server is hosted at {}.</body></html>)",
                               location);
         sendOwn(sock, std::move(reply), tokenPassedOver);
      }
      else
      {
         sendNotFound(sock, req, tokenPassedOver);
      }
      return;
   }

   if (std::string_view{req.target}.starts_with("/native/"))
   {
      sendNotFound(sock, req, tokenPassedOver);
      return;
   }

   if (!chainIsBooted())
   {
      if (req.method == "GET" || req.method == "HEAD")
      {
         std::string location = getUrl(req, sock, rootHost, XAdmin::service);
         auto        reply    = redirect(
             HttpStatus::found,
             R"(<html><body>Node is not connected to any psibase network.  Visit {} for node setup.</body></html>)",
             location);
         psibase::socketSend(sock, psio::to_pssz(std::move(reply)));
      }
      else
      {
         auto reply =
             error(HttpStatus::serviceUnavailable,
                   "<html><body>Node is not connected to any psibase network.</body></html>");
         psibase::socketSend(sock, psio::to_pssz(std::move(reply)));
      }
      return;
   }

   // Forward other requests to HttpServer
   // __Secure-VISITOR says who to bill; the chain's HTTP service reads it
   // and removes it before any app sees the request.
   req.removeCookies([](std::string_view name)
                     {
                        return !name.starts_with("__Host-") && name != "__Secure-VISITOR" &&
                               name != "__Secure-ANON";
                     });

   // Decide whether this request must be identified before app code runs.
   // Only this service can see the connection, so it makes the decision and
   // the chain's HTTP service applies it.
   bool requireIdentity = identityGate();
   bool bypassRequested = false;
   bool forwarded       = false;
   for (const auto& header : req.headers)
   {
      if (header.matches(XHttp::localBypassHeader))
         bypassRequested = true;
      else if (header.matches("forwarded") || header.matches("x-forwarded-for"))
         forwarded = true;
   }
   if (bypassRequested)
   {
      std::erase_if(req.headers,
                    [](const auto& header) { return header.matches(XHttp::localBypassHeader); });
      // A proxy on this machine makes every client look local, so a
      // forwarded request never qualifies.
      if (requireIdentity && !forwarded && to<XAdmin>().isAdmin(std::optional<AccountNumber>{}, std::optional<std::int32_t>{sock},
                                      std::vector<std::optional<IPAddress>>{}))
         requireIdentity = false;
   }

   std::erase_if(req.headers,
                 [](const auto& header) { return header.matches(XHttp::gateHeader); });
   if (requireIdentity)
      req.headers.push_back({XHttp::gateHeader, "1"});

   owned.put({.socket = sock, .owner = HttpServer::service, .tokenPassedOver = passedOver});
   to<HttpServer>().serve(sock, req);
}  // serve()

#endif

PSIBASE_DISPATCH(XHttp)
