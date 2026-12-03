#include <psibase/HttpHeaders.hpp>
#include <psibase/Rpc.hpp>
#include <psibase/api.hpp>
#include <psibase/base64.hpp>
#include <psibase/crypto.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/psibase.hpp>
#include <psibase/webServices.hpp>
#include <psio/json.hpp>
#include <psio/pssz.hpp>
#include <psio/pssz_view.hpp>
#include <services/local/XHttp.hpp>
#include <services/system/HttpServer.hpp>
#include <services/system/HttpServerRequest.hpp>
#include <services/system/RTransact.hpp>
#include <services/system/Transact.hpp>

static constexpr bool enable_print = false;

using namespace psibase;
using namespace LocalService;

namespace SystemService
{
   namespace
   {
      bool isSubdomain(const psibase::HttpRequest& req, std::string_view rootHost)
      {
         return req.host.size() > rootHost.size() + 1  //
                && req.host.ends_with(rootHost)        //
                && req.host[req.host.size() - rootHost.size() - 1] == '.';
      }

      std::optional<AccountNumber> getRedirect(const AccountNumber& account)
      {
         auto row = HttpServer::Tables(HttpServer::service, KvMode::read)
                        .open<RedirectTable>()
                        .get(account);
         if (row)
            return row->destination;
         return std::nullopt;
      }

      std::optional<AccountNumber> getTargetService(const HttpRequest& req,
                                                    std::string_view   rootHost)
      {
         if (!isSubdomain(req, rootHost))
            return std::nullopt;

         return AccountNumber(req.host.substr(0, req.host.size() - rootHost.size() - 1));
      }
   }  // namespace

   void HttpServer::registerServer(AccountNumber server)
   {
      auto sender = getSender();
      check(!sender.subaccount(), "Subaccounts do not have domain names");
      Tables{getReceiver()}.open<RegServTable>().put(RegisteredServiceRow{
          .service = sender,
          .server  = server,
      });
   }

   std::optional<AccountNumber> HttpServer::getServer(AccountNumber service)
   {
      if (auto row = Tables{getReceiver(), KvMode::read}.open<RegServTable>().get(service))
         return row->server;
      return std::nullopt;
   }

   static void checkRecvAuth(const Action& act)
   {
      if (act.sender != HttpServer::service)
         psibase::abortMessage("messages must have " + HttpServer::service.str() +
                               " as the sender");
      if (!(act.service == RTransact::service && act.method == MethodNumber{"recv"}))
         psibase::abortMessage(act.service.str() + "::" + act.method.str() +
                               " is not authorized to receive messages");
   }

   void HttpServer::recv(std::int32_t                        socket,
                         psio::pssz_view<std::vector<char>> data,
                         std::uint32_t                       flags)
   {
      check(getSender() == XHttp::service, "Wrong sender");
      if (socket == producer_multicast)
      {
         auto act = psio::from_pssz<Action>(data);
         checkRecvAuth(act);
         auto _ = recurse();
         psibase::call(act);
      }
   }

   void HttpServer::sendProds(const Action& action)
   {
      if (getSender() != action.service)
         psibase::abortMessage(getSender().str() + " cannot send messages to " + action.service.str());
      checkRecvAuth(action);
      // The message is the packed action, written into the call.
      to<XHttp>().send(producer_multicast, psio::packed(action), 0);
   }

   namespace
   {
      constexpr std::string_view allowedHeaders[] = {"Access-Control-Allow-Credentials",  //
                                                     "Access-Control-Allow-Headers",
                                                     "Access-Control-Allow-Methods",
                                                     "Access-Control-Allow-Origin",
                                                     "Access-Control-Expose-Headers",
                                                     "Access-Control-Max-Age",
                                                     "Allow",
                                                     "Cache-Control",
                                                     "Content-Encoding",
                                                     "Content-Security-Policy",
                                                     "ETag",
                                                     "Location",
                                                     "Set-Cookie",
                                                     "Vary",
                                                     "X-Content-Type-Options"};
      // The list is searched by binary search: a name out of its place
      // would be refused with no other sign.
      static_assert(std::ranges::is_sorted(allowedHeaders));

      // A reply to a request that reached its service through another app's
      // host (`/proxy/<service>/...`, gofractally/psibase#2328) is delivered
      // on that app's origin. The service that answers is not that app, so
      // it may not set a cookie there, and it may not send the browser
      // somewhere else in the app's name.
      void filterProxiedReply(HttpReply& result)
      {
         std::erase_if(result.headers, [](const auto& h) { return h.matches("Set-Cookie"); });
         auto status = static_cast<std::uint16_t>(result.status);
         if (status >= 300 && status < 400)
         {
            std::string_view msg = R"({"error":"the service answered with a redirect, which a proxied request does not follow"})";
            auto             hdrs = allowCors();
            hdrs.push_back({"Cache-Control", "no-store"});
            result = HttpReply{.status      = HttpStatus::badGateway,
                               .contentType = "application/json",
                               .body        = std::vector(msg.begin(), msg.end()),
                               .headers     = std::move(hdrs)};
         }
      }

      void sendReplyImpl(AccountNumber  service,
                         std::int32_t   socket,
                         HttpReply&&    result,
                         bool           proxied = false)
      {
         if (proxied)
            filterProxiedReply(result);
         for (const auto& header : result.headers)
         {
            if (!std::ranges::binary_search(allowedHeaders, header.name))
            {
               abortMessage("service " + service.str() + " attempted to set http header " +
                            header.name);
            }
         }

         to<XHttp>().sendReply(socket, result);
      }

      struct TempPendingRequestRow
      {
         std::int32_t                              socket;
         psibase::AccountNumber                    owner;
         std::optional<std::vector<AccountNumber>> prevOwners;
         // Set when the request came through another app's host: the reply
         // is filtered whenever it is sent (filterProxiedReply).
         std::optional<bool> proxied;
         PSIO_REFLECT(TempPendingRequestRow, socket, owner, prevOwners, proxied)
      };
      using TempPendingRequestTable =
          psibase::Table<TempPendingRequestRow, &TempPendingRequestRow::socket>;

      using Temporary = TemporaryTables<TempPendingRequestTable>;
   }  // namespace

   void HttpServer::deferReply(std::int32_t socket)
   {
      auto sender = getSender();
      auto owned  = Temporary{}.open<TempPendingRequestTable>();
      auto row    = owned.getIndex<0>().get(socket);
      if (row && row->owner == sender)
      {
         PSIBASE_SUBJECTIVE_TX
         {
            auto requests = HttpServer::Session{}.open<PendingRequestTable>();
            requests.put({row->socket, row->owner, row->proxied});
            owned.remove(*row);
            to<XHttp>().autoClose(socket, false);
         }
      }
      else
      {
         abortMessage(sender.str() + " cannot send a response on socket " + std::to_string(socket));
      }
   }

   void HttpServer::claimReply(std::int32_t socket)
   {
      auto sender = getSender();
      PSIBASE_SUBJECTIVE_TX
      {
         auto requests = Session{}.open<PendingRequestTable>();
         auto owned    = Temporary{}.open<TempPendingRequestTable>();
         auto row      = requests.get(socket);
         if (row && row->owner == sender)
         {
            requests.remove(*row);
            owned.put({.socket = row->socket, .owner = row->owner, .proxied = row->proxied});
         }
         else
         {
            abortMessage(sender.str() + " cannot send a response on socket " +
                         std::to_string(socket));
         }
         to<XHttp>().autoClose(socket, true);
      }
   }

   void HttpServer::sendReply(std::int32_t socket, HttpReply result)
   {
      bool okay    = false;
      bool proxied = false;
      auto sender  = getSender();
      auto owned   = Temporary{}.open<TempPendingRequestTable>();
      if (auto row = owned.get(socket))
      {
         if (row->owner == sender)
         {
            proxied = row->proxied.value_or(false);
            owned.remove(*row);
            okay = true;
         }
      }
      else
      {
         PSIBASE_SUBJECTIVE_TX
         {
            auto requests = Session{}.open<PendingRequestTable>();
            auto row      = requests.get(socket);
            if (row && row->owner == sender)
            {
               proxied = row->proxied.value_or(false);
               requests.remove(*row);
               to<XHttp>().autoClose(socket, true);
               okay = true;
            }
         }
      }
      if (!okay)
      {
         abortMessage(sender.str() + " cannot send a response on socket " + std::to_string(socket));
      }
      sendReplyImpl(sender, socket, std::move(result), proxied);
   }

   void HttpServer::giveSocket(std::int32_t socket, AccountNumber service)
   {
      auto sender = getSender();
      auto owned  = Temporary{}.open<TempPendingRequestTable>();
      if (sender == XHttp::service)
      {
         owned.put({.socket = socket, .owner = service});
      }
      else
      {
         auto row = owned.get(socket);
         if (!row || row->owner != sender)
            abortMessage(std::format("{} does not own socket {}", sender.str(), socket));
         if (!row->prevOwners)
            row->prevOwners.emplace();
         row->prevOwners->push_back(sender);
         row->owner = service;
         if (std::ranges::contains(*row->prevOwners, service))
            abortMessage("recursive transfer of socket");
         owned.put(*row);
      }
   }

   bool HttpServer::takeSocket(std::int32_t socket)
   {
      auto sender = getSender();
      auto owned  = Temporary{}.open<TempPendingRequestTable>();
      auto row    = owned.get(socket);
      if (sender == XHttp::service)
      {
         if (!row)
            return false;
         owned.remove(*row);
         return true;
      }
      else
      {
         if (!row || !row->prevOwners)
            return false;

         auto pos = std::ranges::find(*row->prevOwners, sender);
         if (pos == row->prevOwners->end())
            return false;
         row->prevOwners->erase(pos, row->prevOwners->end());
         if (row->prevOwners->empty())
            row->prevOwners.reset();
         row->owner = sender;
         owned.put(*row);
         return true;
      }
   }

   namespace
   {
      constexpr auto supervisorService = AccountNumber{"supervisor"};
      constexpr auto transactService   = AccountNumber{"transact"};
      constexpr auto signInPath        = "/sign-in.html";

      // Requests that must work with no session, or nobody could get one.
      bool gateExempt(AccountNumber service, const HttpRequest& req)
      {
         // Preflights never carry credentials.
         if (req.method == "OPTIONS")
            return true;
         // The sign-in page and the supervisor's own files.
         if (service == supervisorService)
            return true;
         // Shared library, root-domain lookup and the cookie-install endpoint.
         if (service == HttpServer::commonApiService)
            return true;
         if (service == transactService)
         {
            auto path = req.path();
            // Logging in, and transactions, which carry their own signature.
            return path == "/login" || path == "/guest-login" || path == "/push_transaction";
         }
         return false;
      }

      // What someone signed in with a passkey but no account (a guest) may
      // ask an app's host for. A guest is on the way to an account and
      // nowhere else, so this is exactly what the sign-in page and the
      // supervisor behind it request while signing up, recovering or
      // importing an account (taken from a recorded sign-up; extend it only
      // with a reason):
      bool guestMayRequest(AccountNumber app, const HttpRequest& req)
      {
         auto path = req.path();
         // Plugin files: the supervisor loads the plugins the sign-in flow
         // calls (accounts, auth-sig, transact, host and what they import).
         // They are code, the same for everyone.
         if (req.method == "GET" && path.ends_with(".wasm"))
            return true;
         if (req.method != "POST")
            return false;
         // Which service provides each plugin import.
         if (app == AccountNumber{"dyn-ld"})
            return path == "/graphql";
         // The network's name, which the supervisor needs to start.
         if (app == AccountNumber{"branding"})
            return path == "/graphql";
         // Which version of each named plugin file is current, so the
         // supervisor uses the copies it keeps instead of asking for every
         // file. It says about each what a GET of it (allowed above) says,
         // and lists nothing.
         if (app == AccountNumber{"sites"})
            return path == "/plugin-hashes";
         // Whether an account exists and which service authorizes it.
         if (app == AccountNumber{"accounts"})
            return path == "/graphql";
         // An account's keys and state, and the packing of the owner actions
         // the sign-in page signs with keys from the passkey.
         if (app == AccountNumber{"auth-sig"})
            return path == "/graphql" || path.starts_with("/pack_action/");
         return false;
      }

      // Who a request is from, as the transaction service reads its
      // tokens (RTransact::getSession), or nobody if its answer cannot be
      // read (gofractally/psibase#2338).
      //
      // Every request passes through here before anything else is looked
      // at, and the answer is a record both services must agree on. They
      // are separate packages: when only one of them has been upgraded and
      // the record has changed, a typed call aborts, and with it every
      // request to the chain, the transaction that would finish the upgrade
      // included. So the answer is read by hand: one that does not decode
      // as this service's SessionInfo is taken for "nobody". The node then
      // behaves as for a signed-out visitor, and `/push_transaction`, which
      // needs no session, still gets through.
      //
      // `reentry` is the caller's `recurse()`: it lets the transaction
      // service call back into this one while it lives.
      template <typename Guard>
      SessionInfo sessionOf(const HttpRequest& req, const Guard& /*reentry*/)
      {
         // One buffer, as a typed call makes it: a request can carry a body
         // of megabytes, and a second copy of it does not fit in memory.
         auto action = psio::reflect<RTransact>::proxy<ActionViewProxy>{HttpServer::service,
                                                                        RTransact::service}
                           .getSession(req);
         auto bytes = psibase::call(action.bytes());
         if (!psio::validate_pssz<SessionInfo>(bytes).ok())
            return {};
         return psio::from_pssz<SessionInfo>(bytes);
      }

      // Whether `app` made itself public (setPublic): it serves someone who
      // is not signed in to an account, and is who such a request is
      // charged to (gofractally/psibase#2329, #2328).
      bool isPublicApp(AccountNumber app)
      {
         return HttpServer::Tables(HttpServer::service, KvMode::read)
             .open<PublicTable>()
             .get(app)
             .has_value();
      }

      // Whether this request to `app`'s host is answered for someone who is
      // not signed in to an account. The one place that decides it.
      //
      // A public app's own requests are, whatever they are: the service
      // behind the host is told nobody is asking, and decides. What is
      // asked of ANOTHER service through the app's host (/proxy/<other>/)
      // is not: that service did not make itself public, and an account
      // answers for what it is asked.
      bool servedSignedOut(AccountNumber app, const HttpRequest& req)
      {
         if (std::string_view{req.target}.starts_with("/proxy/"))
            return false;
         return isPublicApp(app);
      }


      // ---------------------------------------------------------------
      // The settings store (gofractally/psibase#2376).
      //
      // What an account's apps keep on the node: rows of ciphertext under
      // names the browser made, which the node can neither open nor
      // understand. Answered here and not by a service behind a host,
      // because only here are the host's session and the host's app known,
      // and neither is taken from the request.
      //
      // Asked by the supervisor's frame alone (its origin), never by an
      // app's own page: an app's script must not be able to delete or put
      // back the supervisor's rows. And only with an ACCOUNT's session.
      constexpr auto        storeHostScope   = AccountNumber{"supervisor"};
      constexpr std::size_t storeMaxNames    = 16;
      constexpr std::size_t storeMaxValue    = 100 * 1024 + 28;
      constexpr std::uint32_t storeAppRows   = 64;
      constexpr std::uint64_t storeAppBytes  = 1024 * 1024;
      constexpr std::uint32_t storeHostRows  = 256;
      constexpr std::uint64_t storeHostBytes = 1024 * 1024;

      struct StoreRead
      {
         std::string              scope;
         std::vector<std::string> names;
         PSIO_REFLECT(StoreRead, scope, names)
      };
      struct StoreOp
      {
         std::string                name;
         std::optional<std::string> value;     // absent: the row is removed
         std::optional<std::string> expected;  // the SHA-256 (hex) of the value read before
         std::optional<bool>        absent;    // true: there must be no such row
         PSIO_REFLECT(StoreOp, name, value, expected, absent)
      };
      struct StoreWrite
      {
         std::string          scope;
         std::vector<StoreOp> ops;
         PSIO_REFLECT(StoreWrite, scope, ops)
      };
      struct StoreClear
      {
         std::string scope;
         PSIO_REFLECT(StoreClear, scope)
      };

      std::optional<Checksum256> storeName(std::string_view hex)
      {
         if (hex.size() != 64)
            return std::nullopt;
         Checksum256 out;
         for (std::size_t i = 0; i < 32; ++i)
         {
            auto digit = [](char c) -> int
            {
               if (c >= '0' && c <= '9')
                  return c - '0';
               if (c >= 'a' && c <= 'f')
                  return c - 'a' + 10;
               return -1;
            };
            int hi = digit(hex[2 * i]), lo = digit(hex[2 * i + 1]);
            if (hi < 0 || lo < 0)
               return std::nullopt;
            out[i] = static_cast<unsigned char>(hi * 16 + lo);
         }
         return out;
      }

      std::string storeHex(const Checksum256& value)
      {
         static constexpr char digits[] = "0123456789abcdef";
         std::string           out;
         for (unsigned char byte : value)
         {
            out += digits[byte >> 4];
            out += digits[byte & 15];
         }
         return out;
      }

      // The supervisor's origin for this request's network, as a browser
      // writes it: secure, and with the port the request came on.
      bool fromSupervisor(const HttpRequest& req)
      {
         auto origin = req.getHeader("origin");
         if (!origin)
            return false;
         std::string root = to<XHttp>().rootHost(req.host);
         std::string host =
             supervisorService.str() + "." + root + std::string{hostHeaderPortSuffix(req)};
         std::string_view o{*origin};
         if (o.starts_with("https://"))
            return o.substr(8) == host;
         if (o.starts_with("http://") && o.substr(7) == host)
            return root == "localhost" || root.ends_with(".localhost");
         return false;
      }

      HttpReply storeReply(const HttpRequest& req,
                           HttpStatus         status,
                           std::string_view   body = {},
                           std::string_view   type = "application/json")
      {
         std::vector<HttpHeader> headers{{"Cache-Control", "no-store"}, {"Vary", "Origin"}};
         // Only the supervisor's page is told anything it can read.
         if (fromSupervisor(req))
         {
            headers.push_back(
                {"Access-Control-Allow-Origin", std::string{*req.getHeader("origin")}});
            // No credentials: the page attaches the account's token itself.
            // This host's cookie, sent from another origin's page, is not
            // taken for the account (see `crossOrigin` in serve).
            headers.push_back({"Access-Control-Allow-Methods", "POST, OPTIONS"});
            headers.push_back({"Access-Control-Allow-Headers", "authorization, content-type"});
         }
         return HttpReply{.status      = status,
                          .contentType = std::string{type},
                          .body        = std::vector(body.begin(), body.end()),
                          .headers     = std::move(headers)};
      }

      HttpReply storeError(const HttpRequest& req, HttpStatus status, std::string_view why)
      {
         return storeReply(req, status, "{\"error\":\"" + std::string{why} + "\"}");
      }

      // `app`: the app of the host that was asked. `user`: its session's
      // account, if it has one.
      HttpReply serveStore(const HttpRequest&           req,
                           AccountNumber                app,
                           std::optional<AccountNumber> user)
      {
         if (req.method == "OPTIONS")
            return storeReply(req, HttpStatus::noContent, {}, "text/plain");
         if (!fromSupervisor(req))
            return storeError(req, HttpStatus::forbidden,
                              "only the supervisor's page reads and writes what an account keeps");
         if (req.method != "POST")
            return storeError(req, HttpStatus::methodNotAllowed, "POST");
         if (!user)
            return storeError(req, HttpStatus::unauthorized,
                              "this host has no account's session");
         if (req.contentType != "application/json")
            return storeError(req, HttpStatus::unsupportedMediaType, "application/json");

         auto path = req.path();
         auto body = std::span<const char>{req.body.data(), req.body.size()};
         auto scopeOf = [&](std::string_view scope) -> std::optional<AccountNumber>
         {
            if (scope == "app")
               return app;
            if (scope == "host")
               return storeHostScope;
            return std::nullopt;
         };

         if (path == "/common/store/read")
         {
            StoreRead ask;
            if (!psio::decode_json_checked(psio::ijson{}, body, ask).ok())
               return storeError(req, HttpStatus::badRequest, "not a read");
            auto scope = scopeOf(ask.scope);
            if (!scope || ask.names.empty() || ask.names.size() > storeMaxNames)
               return storeError(req, HttpStatus::badRequest, "a scope and 1 to 16 names");
            std::vector<Checksum256> names;
            for (const auto& text : ask.names)
            {
               auto name = storeName(text);
               if (!name)
                  return storeError(req, HttpStatus::badRequest, "a name is 64 hex digits");
               names.push_back(*name);
            }
            std::string out = "{\"rows\":[";
            auto        rows = HttpServer::Subjective{}.open<StoredTable>();
            PSIBASE_SUBJECTIVE_TX
            {
               out = "{\"rows\":[";
               for (std::size_t i = 0; i < names.size(); ++i)
               {
                  if (i)
                     out += ',';
                  out += "{\"name\":\"" + storeHex(names[i]) + "\",\"value\":";
                  if (auto row = rows.get(std::tuple(*user, *scope, names[i])))
                     out += "\"" + toBase64(row->value) + "\"}";
                  else
                     out += "null}";
               }
            }
            out += "]}";
            return storeReply(req, HttpStatus::ok, out);
         }

         if (path == "/common/store/write")
         {
            StoreWrite ask;
            if (!psio::decode_json_checked(psio::ijson{}, body, ask).ok())
               return storeError(req, HttpStatus::badRequest, "not a write");
            auto scope = scopeOf(ask.scope);
            if (!scope || ask.ops.empty() || ask.ops.size() > storeMaxNames)
               return storeError(req, HttpStatus::badRequest, "a scope and 1 to 16 changes");
            struct Change
            {
               Checksum256                      name;
               std::optional<std::vector<char>> value;
               std::optional<Checksum256>       expected;
               bool                             absent = false;
            };
            std::vector<Change> changes;
            for (const auto& op : ask.ops)
            {
               Change change;
               auto   name = storeName(op.name);
               if (!name)
                  return storeError(req, HttpStatus::badRequest, "a name is 64 hex digits");
               change.name = *name;
               for (const auto& earlier : changes)
                  if (earlier.name == change.name)
                     return storeError(req, HttpStatus::badRequest, "a name twice");
               if (op.value)
               {
                  if (!validateBase64(*op.value))
                     return storeError(req, HttpStatus::badRequest, "a value is base64");
                  change.value = fromBase64(*op.value);
                  if (change.value->empty() || change.value->size() > storeMaxValue)
                     return storeReply(req, HttpStatus::contentTooLarge,
                                       "{\"error\":\"a value is 1 byte to 102428\"}");
               }
               change.absent = op.absent.value_or(false);
               if (op.expected)
               {
                  change.expected = storeName(*op.expected);
                  if (!change.expected || change.absent)
                     return storeError(req, HttpStatus::badRequest,
                                       "expected is 64 hex digits, or absent is true");
               }
               changes.push_back(std::move(change));
            }
            const auto maxRows  = *scope == storeHostScope ? storeHostRows : storeAppRows;
            const auto maxBytes = *scope == storeHostScope ? storeHostBytes : storeAppBytes;
            enum class Outcome { written, changed, over };
            Outcome outcome = Outcome::written;
            auto    rows    = HttpServer::Subjective{}.open<StoredTable>();
            auto    uses    = HttpServer::Subjective{}.open<StoredUseTable>();
            PSIBASE_SUBJECTIVE_TX
            {
               outcome  = Outcome::written;
               auto use = uses.get(std::tuple(*user, *scope))
                              .value_or(StoredUseRow{.account = *user, .app = *scope});
               std::vector<std::optional<StoredRow>> before;
               // Everything is looked at before anything is written: a
               // change that does not find what it expects, or a batch that
               // would pass the bound, writes nothing.
               for (const auto& change : changes)
               {
                  auto row = rows.get(std::tuple(*user, *scope, change.name));
                  if (change.absent && row)
                     outcome = Outcome::changed;
                  if (change.expected &&
                      (!row || sha256(row->value.data(), row->value.size()) != *change.expected))
                     outcome = Outcome::changed;
                  if (row)
                  {
                     use.rows  -= 1;
                     use.bytes -= row->value.size();
                  }
                  if (change.value)
                  {
                     use.rows  += 1;
                     use.bytes += change.value->size();
                  }
                  before.push_back(std::move(row));
               }
               if (outcome == Outcome::written && (use.rows > maxRows || use.bytes > maxBytes))
                  outcome = Outcome::over;
               if (outcome == Outcome::written)
               {
                  for (std::size_t i = 0; i < changes.size(); ++i)
                  {
                     if (changes[i].value)
                        rows.put(StoredRow{*user, *scope, changes[i].name, *changes[i].value});
                     else if (before[i])
                        rows.remove(*before[i]);
                  }
                  if (use.rows == 0)
                     uses.erase(std::tuple(*user, *scope));
                  else
                     uses.put(use);
               }
            }
            if (outcome == Outcome::changed)
               return storeError(req, HttpStatus::conflict,
                                 "a row is not what was expected: nothing was written");
            if (outcome == Outcome::over)
               return storeReply(req, HttpStatus::contentTooLarge,
                                 "{\"error\":\"more than this account may keep here: nothing was "
                                 "written\"}");
            return storeReply(req, HttpStatus::noContent, {}, "text/plain");
         }

         if (path == "/common/store/clear")
         {
            StoreClear ask;
            if (!psio::decode_json_checked(psio::ijson{}, body, ask).ok() || ask.scope != "app")
               return storeError(req, HttpStatus::badRequest,
                                 "only what the account keeps under this app is cleared");
            auto rows = HttpServer::Subjective{}.open<StoredTable>();
            auto uses = HttpServer::Subjective{}.open<StoredUseTable>();
            PSIBASE_SUBJECTIVE_TX
            {
               std::vector<StoredRow> found;
               auto                   index = rows.getIndex<0>().subindex(std::tuple(*user, app));
               for (auto row : index)
                  found.push_back(std::move(row));
               for (const auto& row : found)
                  rows.remove(row);
               uses.erase(std::tuple(*user, app));
            }
            return storeReply(req, HttpStatus::noContent, {}, "text/plain");
         }
         return storeError(req, HttpStatus::notFound, "read, write or clear");
      }

      // True for a top-level page load, where a redirect is the right answer.
      bool isNavigation(const HttpRequest& req)
      {
         if (req.method != "GET")
            return false;
         if (auto mode = req.getHeader("sec-fetch-mode"))
            return *mode == "navigate";
         // Clients that do not send fetch metadata: go by what they accept.
         if (auto accept = req.getHeader("accept"))
            return accept->find("text/html") != std::string_view::npos;
         return false;
      }

      // The host a browser says a request came from: the Origin header, or
      // the origin part of Referer for requests that carry no Origin (an
      // image, a script). A page's script can leave either out; it cannot
      // set either to another origin.
      std::optional<std::string_view> sourceHost(const HttpRequest& req)
      {
         auto hostOf = [](std::string_view url) -> std::optional<std::string_view>
         {
            auto pos = url.find("://");
            if (pos == std::string_view::npos)
               return std::nullopt;
            auto host = url.substr(pos + 3);
            host      = host.substr(0, host.find('/'));
            host      = host.substr(0, host.find(':'));
            if (host.empty())
               return std::nullopt;
            return host;
         };
         if (auto origin = req.getHeader("origin"))
            if (auto host = hostOf(*origin))
               return host;
         if (auto referer = req.getHeader("referer"))
            return hostOf(*referer);
         return std::nullopt;
      }

      // A request made by a page of another subdomain of this network
      // (gofractally/psibase#2328, 4.2). An app's page talks to its own
      // host; what it wants of another service it asks for through its own
      // host (`/proxy/<service>/...`), so that the request names the app's
      // user and is recorded as made through that app. A request sent
      // straight to another app's host carries that host's session or none.
      //
      // The browser says so: it labels every request with Sec-Fetch-Site,
      // and a page's script can neither change nor remove the label. A
      // request without the label was not made by a page (the command
      // line tool, a script, another node) and is not what this is about:
      // such a client has no session of the visitor's to misuse, and says
      // who it is with a token of its own. Which subdomain the request
      // came from is read from Origin, or Referer where there is no
      // Origin; a page can leave those out, not set them to another's.
      struct CrossSubdomain
      {
         bool             is = false;
         std::string_view from;  // the other subdomain's label, when known
      };
      CrossSubdomain fromAnotherSubdomain(const HttpRequest& req, std::string_view root)
      {
         auto site = req.getHeader("sec-fetch-site");
         if (!site || *site != "same-site")
            return {};  // not a page; or this host's own page, another site, the address bar
         std::string_view own = req.host;
         own                  = own.substr(0, own.find(':'));
         root                 = root.substr(0, root.find(':'));
         auto source          = sourceHost(req);
         if (!source)
            return {.is = true};
         if (iequal(*source, own))
            return {};
         if (iequal(*source, root))
            return {.is = true};
         if (source->size() > root.size() + 1 &&
             iequal(source->substr(source->size() - root.size()), root) &&
             (*source)[source->size() - root.size() - 1] == '.')
            return {.is = true, .from = source->substr(0, source->size() - root.size() - 1)};
         return {.is = true};
      }

      // The sources that may ask any app's host: the supervisor, which acts
      // for the user in every app, and the node's own services (their names
      // begin with "x-", which no ordinary account's can).
      bool trustedSource(std::string_view label)
      {
         return iequal(label, "supervisor") || label.starts_with("x-") || label.starts_with("X-");
      }

      // True when the request names an origin other than its own host.
      bool crossOrigin(const HttpRequest& req)
      {
         auto origin = req.getHeader("origin");
         if (!origin)
            return false;
         auto pos = origin->find("://");
         if (pos == std::string_view::npos)
            return true;
         auto host = origin->substr(pos + 3);
         host      = host.substr(0, host.find(':'));
         std::string_view own = req.host;
         own                  = own.substr(0, own.find(':'));
         return !iequal(host, own);
      }

      std::string percentEncode(std::string_view in)
      {
         static const char digits[] = "0123456789ABCDEF";
         std::string       out;
         for (unsigned char ch : in)
         {
            if (std::isalnum(ch) || ch == '-' || ch == '_' || ch == '.' || ch == '~' || ch == '/')
               out += static_cast<char>(ch);
            else
            {
               out += '%';
               out += digits[ch >> 4];
               out += digits[ch & 15];
            }
         }
         return out;
      }
   }  // namespace

   void HttpServer::serve(std::int32_t sock, HttpRequest req)
   {
      check(getSender() == XHttp::service, "Wrong sender");

      // x-http, the only caller, decides whether this request must be
      // attributable and says so in a header it lets no client set. A
      // header keeps the two services upgradable one at a time: an older
      // x-http sends none (gate off), an older http service ignores it.
      bool requireIdentity = req.getHeader(XHttp::gateHeader).has_value();
      std::erase_if(req.headers,
                    [](const auto& header) { return header.matches(XHttp::gateHeader); });

      auto session = sessionOf(req, recurse());
      auto user    = session.user;

      // A page of one app asking another app's host. Browsers send this
      // host's cookies along when the page asks them to, so the app must
      // not take the cookie as the user speaking: it answers as it would
      // an anonymous caller, and the request is only billed. A caller that
      // attaches a token itself (the supervisor does) means it.
      if (!session.bearer && crossOrigin(req))
         user.reset();

      // A token being given up (gofractally/psibase#2328): kept as it
      // came, because no service is shown a token, and handed to the one
      // that issued it once the host is known to be that service's.
      std::optional<HttpRequest> givenUp;
      if (session.bearer && req.method == "POST" && req.path() == "/logout")
         givenUp = req;

      // Remove sensitive headers
      http_detail::stripAuthenticationHeaders(req);
      http_detail::stripViaHeader(req);

      // Extract subdomain
      auto root        = to<XHttp>().rootHost(req.host);
      auto service_opt = getTargetService(req, root);

      // A browser that nobody is signed in on is given an id of its own
      // (gofractally/psibase#2328, 4.1): a cookie for all of the network's
      // hosts, which no page and no app is shown, carrying a random id
      // this node signed. An address is shared by everyone behind one
      // router; this is what tells one of them from another, so that what
      // a visitor used before signing up can be charged to the account
      // they make. It is set only on answers that are never cached (the
      // way to the sign-in page, and "nobody" to whoami), and only when
      // the browser sent none.
      auto withAnonCookie = [&](std::vector<HttpHeader> hdrs)
      {
         if (session.identified() || !session.anon.empty() || root.empty())
            return hdrs;
         std::string domain{root};
         domain     = domain.substr(0, domain.find(':'));
         auto token = recurse().to<RTransact>().newAnonToken(std::string{root});
         hdrs.push_back({"Set-Cookie",
                         "__Secure-ANON=" + token + "; Domain=" + domain +
                             "; Path=/; SameSite=Lax; Secure; HttpOnly; Max-Age=31536000"});
         return hdrs;
      };

      if (givenUp && service_opt && *service_opt == Transact::service)
         recurse().to<RTransact>().retireToken(std::move(*givenUp));

      // No requests between app subdomains. A link from one app to another
      // is a page navigation and is let through; so is the supervisor's
      // frame, which every app embeds. Everything else a page asks of
      // another app's host is refused: it goes through the page's own host.
      if (service_opt && *service_opt != supervisorService)
      {
         auto cross = fromAnotherSubdomain(req, root);
         if (cross.is && !trustedSource(cross.from))
         {
            auto dest     = req.getHeader("sec-fetch-dest");
            bool topLevel = isNavigation(req) && (!dest || *dest == "document");
            if (!topLevel)
            {
               std::string_view msg =
                   R"({"error":"a page may not ask another app's host; use /proxy/<service>/ on its own host"})";
               auto hdrs = allowCors();
               hdrs.push_back({"Cache-Control", "no-store"});
               sendReplyImpl(HttpServer::service, sock,
                             {.status      = HttpStatus::forbidden,
                              .contentType = "application/json",
                              .body        = std::vector(msg.begin(), msg.end()),
                              .headers     = std::move(hdrs)});
               return;
            }
         }
      }

      auto redirect = [&](const psibase::AccountNumber& subdomain)
      {
         auto loc  = getSiblingUrl(req, std::optional{sock}, subdomain, true);
         auto hdrs = allowCors();
         hdrs.push_back({"Location", loc});
         HttpReply reply{.status      = HttpStatus::permanentRedirect,
                         .contentType = "text/html",
                         .headers     = std::move(hdrs)};
         sendReplyImpl(HttpServer::service, sock, std::move(reply));
      };

      // If the root host is requested directly, redirect to the homepage
      if (!service_opt)
      {
         // To the app the network chose for its bare name (setFrontPage)
         auto front =
             Tables(HttpServer::service, KvMode::read).open<FrontPageTable>().get({});
         redirect(front ? front->app : homepageService);
         return;
      }

      // Subaccounts don't have domain names. This is a defensive check
      // that should never be reached, because the subaccount separator
      // is not allowed in a hostname.
      if (service_opt->subaccount())
      {
         std::string msg = "The resource '" + req.target + "' was not found";
         sendReplyImpl(HttpServer::service, sock,
                       {.status      = HttpStatus::notFound,
                        .contentType = "text/html",
                        .body        = std::vector(msg.begin(), msg.end()),
                        .headers     = allowCors()});
         return;
      }

      // If the subdomain has a redirect set, that takes precedence
      if (auto dest = getRedirect(*service_opt))
      {
         redirect(*dest);
         return;
      }

      // If the path is to the common api, force proxy to the common api service
      auto service =
          (req.target.starts_with(HttpServer::commonApiPrefix) ? HttpServer::commonApiService
                                                               : service_opt.value());

      // No app code runs for a request that nobody can be billed for. And an
      // app's page is for an account: someone who has only a passkey (a
      // guest) or only a visitor identity is sent to the sign-in page, where
      // the next step is to make or choose an account. Of a guest's other
      // requests only those that signing up needs are answered
      // (guestMayRequest).
      //
      // An app that made itself public is the exception: it answers whoever
      // comes, and what they ask for is the app's own to pay for.
      bool navigation = isNavigation(req);
      bool guestOnly  = !session.user && !session.guest.empty();
      if (requireIdentity && !session.user && !gateExempt(service, req) &&
          (!session.billable() || navigation ||
           (guestOnly && !guestMayRequest(*service_opt, req))) &&
          !servedSignedOut(*service_opt, req))
      {
         if (navigation)
         {
            auto loc = getSiblingUrl(req, std::optional{sock}, supervisorService, false);
            loc.pop_back();  // getSiblingUrl ends with '/'
            loc += signInPath;
            loc += "?app=" + service_opt->str() + "&path=" + percentEncode(req.target);
            auto hdrs = allowCors();
            hdrs.push_back({"Location", loc});
            hdrs.push_back({"Cache-Control", "no-store"});
            sendReplyImpl(HttpServer::service, sock,
                          {.status      = HttpStatus::found,
                           .contentType = "text/html",
                           .headers     = withAnonCookie(std::move(hdrs))});
         }
         else
         {
            std::string_view msg  = R"({"error":"sign-in required"})";
            auto             hdrs = allowCors();
            hdrs.push_back({"Cache-Control", "no-store"});
            sendReplyImpl(HttpServer::service, sock,
                          {.status      = HttpStatus::unauthorized,
                           .contentType = "application/json",
                           .body        = std::vector(msg.begin(), msg.end()),
                           .headers     = std::move(hdrs)});
         }
         return;
      }

      // `/common/whoami`: which account this host's session is, for the
      // host's own page (gofractally/psibase#2328). A page cannot read its
      // session cookie, and the service behind this host is never shown it,
      // so only this service can say. A page asks after a switch, and when
      // it has reason to doubt that what it shows is who the node takes it
      // for. The answer is the account or null and nothing else, and is
      // never kept by a cache. It says nothing of a guest or a visitor.
      if (req.method == "GET" && req.path() == "/common/whoami")
      {
         std::string body = user ? "{\"account\":\"" + user->str() + "\"}" : "{\"account\":null}";
         auto        hdrs = allowCors();
         hdrs.push_back({"Cache-Control", "no-store"});
         sendReplyImpl(HttpServer::service, sock,
                       {.status      = HttpStatus::ok,
                        .contentType = "application/json",
                        .body        = std::vector(body.begin(), body.end()),
                        .headers     = user ? std::move(hdrs) : withAnonCookie(std::move(hdrs))});
         return;
      }

      // `/common/store/...`: what the session's account keeps on this node
      // under this host's app (gofractally/psibase#2376).
      if (service_opt && req.path().starts_with("/common/store/"))
      {
         sendReplyImpl(HttpServer::service, sock, serveStore(req, *service_opt, user));
         return;
      }

      // `/proxy/<other>/<path>`: another service, asked through this app's
      // own host (gofractally/psibase#2328, 4.3). The request has passed
      // everything above as a request to this app, so it carries this
      // app's session, and its use is this app's user's. It is handed to
      // <other> as a request to <other>'s host for <path>, from NOBODY,
      // with the app it came through (viaHeader).
      //
      // From nobody, because the one asking is this app's page, not the
      // user: services answer a user's private queries to "the user
      // themselves" (the caller's account equals the account asked about),
      // and given the user here every app could read its user's data at
      // every other service without the user being asked. That question
      // is what the other service's plugin is for. So <other> answers
      // what it answers anyone. What the request is, is not looked at: a
      // service answering a request cannot change chain state.
      bool                       proxied     = false;
      constexpr std::string_view proxyPrefix = "/proxy/";
      if (std::string_view{req.target}.starts_with(proxyPrefix))
      {
         auto notFound = [&]
         {
            std::string_view msg = R"({"error":"no such service to ask through /proxy/"})";
            sendReplyImpl(HttpServer::service, sock,
                          {.status      = HttpStatus::notFound,
                           .contentType = "application/json",
                           .body        = std::vector(msg.begin(), msg.end()),
                           .headers     = allowCors()});
         };
         std::string_view rest = std::string_view{req.target}.substr(proxyPrefix.size());
         std::string_view name = rest.substr(0, rest.find_first_of("/?"));
         std::string      path{rest.substr(name.size())};
         if (path.empty() || path[0] != '/')
            path.insert(path.begin(), '/');
         AccountNumber other{name};
         // Not the node's own services (they are not routed here), and not
         // the paths every host answers for the platform itself: those
         // set and end sessions and are a host's own.
         if (name.empty() || other == AccountNumber{} || other.str() != name ||
             name.starts_with("x-") || path.starts_with(HttpServer::commonApiPrefix) ||
             path.starts_with(proxyPrefix))
         {
            notFound();
            return;
         }
         // A service that only redirects (the home page's name) is asked
         // where it is served.
         if (auto dest = getRedirect(other))
            other = *dest;
         req.headers.push_back(
             {std::string{http_detail::viaHeader}, service_opt->str()});
         req.target = std::move(path);
         req.host   = other.str() + "." + root;
         service    = other;
         proxied    = true;
      }

      // First check the registered server
      auto                     registered = getServer(service);
      std::optional<HttpReply> result;
      psibase::AccountNumber   server;

      auto owned = Temporary{getReceiver()}.open<TempPendingRequestTable>();

      auto checkServer = [&](psibase::AccountNumber srv)
      {
         server = srv;
         owned.put({.socket  = sock,
                    .owner   = server,
                    .proxied = proxied ? std::optional{true} : std::nullopt});
         return recurse().to<ServerInterface>(server).serveSys(
             req, std::optional{sock}, proxied ? std::optional<AccountNumber>{} : user);
      };

      if (registered)
      {
         result = checkServer(*registered);
      }

      // Otherwise, check the sites service
      if (!registered || (!result && owned.get(sock)))
      {
         result = checkServer("sites"_a);
      }

      if (owned.get(sock))
      {
         if (result)
         {
            // A service's own answer to a preflight may be kept by the
            // browser like the default one, if it is an answer (2xx) and
            // allows something: a refusal is not kept.
            if (req.method == "OPTIONS" && static_cast<int>(result->status) / 100 == 2 &&
                HttpHeader::get(result->headers, "Access-Control-Allow-Origin"))
               http_detail::setPreflightMaxAge(result->headers);
            sendReplyImpl(server, sock, std::move(*result), proxied);
         }
         else if (req.method == "OPTIONS")
         {
            sendReplyImpl(server, sock,
                          {.status = HttpStatus::ok,
                           .headers = http_detail::defaultPreflightHeaders()});
         }
         else
         {
            std::string msg = "The resource '" + req.target + "' was not found";
            sendReplyImpl(server, sock,
                          {.status      = HttpStatus::notFound,
                           .contentType = "text/html",
                           .body        = std::vector(msg.begin(), msg.end()),
                           .headers     = allowCors()});
         }
      }
   }  // serve()

   std::optional<HttpReply> HttpServer::query(HttpRequest req)
   {
      check(getSender() == XHttp::service, "Wrong sender");

      bool requireIdentity = req.getHeader(XHttp::gateHeader).has_value();
      std::erase_if(req.headers,
                    [](const auto& header) { return header.matches(XHttp::gateHeader); });
      // A query from the socket came through no app: it cannot say it did
      http_detail::stripViaHeader(req);

      // Who is asking: the token the query was sent with, or nobody. (A
      // page's cookie is never here: the socket's owner attaches a token.)
      auto session = sessionOf(req, recurse());
      auto user    = session.user;
      http_detail::stripAuthenticationHeaders(req);

      auto root        = to<XHttp>().rootHost(req.host);
      auto service_opt = getTargetService(req, root);
      if (!service_opt || service_opt->subaccount() || getRedirect(*service_opt))
         return {};

      auto service =
          (req.target.starts_with(HttpServer::commonApiPrefix) ? HttpServer::commonApiService
                                                               : service_opt.value());
      bool guestOnly = !session.user && !session.guest.empty();
      if (requireIdentity && !session.user && !gateExempt(service, req) &&
          (!session.billable() || (guestOnly && !guestMayRequest(*service_opt, req))) &&
          !servedSignedOut(*service_opt, req))
      {
         std::string_view msg = R"({"error":"sign-in required"})";
         return HttpReply{.status      = HttpStatus::unauthorized,
                          .contentType = "application/json",
                          .body        = std::vector(msg.begin(), msg.end())};
      }

      std::optional<HttpReply> result;
      if (auto registered = getServer(service))
         result = recurse().to<ServerInterface>(*registered)
                      .serveSys(req, std::optional<std::int32_t>{}, user);
      if (!result)
         result = recurse().to<ServerInterface>("sites"_a)
                      .serveSys(req, std::optional<std::int32_t>{}, user);
      return result;
   }

   std::string HttpServer::rootHost(psio::pssz_view<std::string> host)
   {
      return to<XHttp>().rootHost(host);
   }

   std::string HttpServer::getSiblingUrl(const psibase::HttpRequest& req,
                                         std::optional<std::int32_t> socket,
                                         AccountNumber               destination,
                                         bool                        keepTarget)
   {
      auto rootHost = to<XHttp>().rootHost(req.host);

      check(iequal(req.host, rootHost) || isSubdomain(req, rootHost),
            "request host invalid: \"" + req.host + "\"");

      std::string siblingUrlHost = destination.str();
      siblingUrlHost.push_back('.');
      siblingUrlHost.append(rootHost);

      std::string scheme;
      if (auto proto = forwardedProto(req))
         scheme = *proto + "://";
      else if (socket)
         scheme = to<XHttp>().isSecure(*socket) ? "https://" : "http://";
      else
         scheme = isLocalhost(req) ? "http://" : "https://";

      std::string url = scheme + siblingUrlHost;

      url.append(hostHeaderPortSuffix(req));

      url += (keepTarget ? req.target : "/");

      return url;
   }

   void HttpServer::setRedirect(AccountNumber destination)
   {
      auto sender = getSender();
      check(!sender.subaccount(), "Subaccounts do not have domain names");
      check(destination != sender, "redirect destination must not be the sender");
      Tables{getReceiver()}.open<RedirectTable>().put(RedirectRow{
          .account     = sender,
          .destination = destination,
      });
   }

   void HttpServer::setPublic(bool isPublic)
   {
      auto sender = getSender();
      check(!sender.subaccount(), "Subaccounts do not have domain names");
      auto table = Tables{getReceiver()}.open<PublicTable>();
      if (isPublic)
         table.put(PublicRow{.account = sender});
      else
         table.erase(sender);
   }

   bool HttpServer::isPublic(AccountNumber app)
   {
      return isPublicApp(app);
   }

   void HttpServer::setFrontPage(AccountNumber app)
   {
      check(getSender() == getReceiver(), "Only the http service sets the network's front page");
      check(!app.subaccount() && app != AccountNumber{}, "Not an app with a domain name");
      Tables{getReceiver()}.open<FrontPageTable>().put(FrontPageRow{.app = app});
   }

   void HttpServer::clearRedirect()
   {
      auto table = Tables{getReceiver()}.open<RedirectTable>();
      table.erase(getSender());
   }
}  // namespace SystemService

PSIBASE_DISPATCH(SystemService::HttpServer)
