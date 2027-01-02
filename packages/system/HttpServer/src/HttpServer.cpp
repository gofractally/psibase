#include <algorithm>
#include <psibase/HttpHeaders.hpp>
#include <psibase/Rpc.hpp>
#include <psibase/api.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/psibase.hpp>
#include <psibase/serveSite.hpp>
#include <psibase/webServices.hpp>
#include <psio/pssz.hpp>
#include <psio/pssz_view.hpp>
#include <services/local/XHttp.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/BrowserSubmission.hpp>
#include <services/system/HttpServer.hpp>
#include <services/system/HttpServerRequest.hpp>
#include <services/system/RTransact.hpp>
#include <services/system/GraphqlProxy.hpp>
#include <services/system/Transact.hpp>
#include <services/user/Sites.hpp>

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

      // A debug spelling must never become an origin, a login name or a
      // redirect. Direct spellings need no extra database access. The
      // name of a number made from a hash is asked of accounts
      // (services/system/Accounts.hpp, numberedName): `<primary>+N` for a
      // sub-account, with the primary's name as it was registered.
      //
      // ONE ACCOUNT HAS A ROW AND NO NAME: a sub-account of a long name
      // whose primary has no row. NO SUCH ROW CAN BE WRITTEN: the accounts
      // service makes no sub-account without its primary's row and takes
      // no row away, so it is a row of before that rule. For such an
      // account the answer is its number written out (`#...+N`), which is
      // no name and no host's label, and that is the one case where a
      // debug spelling leaves here.
      //
      // THE ANSWER IS THE SAME FOR EVERY CALLER. A request of such an
      // account's session is answered all the same, and told that number.
      // The callers that make a host of the answer (the host of a proxied
      // request, `getSiblingUrl`) make `#...+N.<root>` of it, which is no
      // host any request arrives on, where they ended before. An account
      // that has no row at all is refused as before.
      std::string registeredName(AccountNumber id)
      {
         if (!id.isHashed())
            return id.str();
         if (auto name = numberedName(id))
            return std::move(*name);
         check(to<Accounts>().exists(id), "unknown account");
         return id.str();
      }

      // Whether `label`, a host's, is the name of the account `id`. A
      // label is a primary account's name (it holds no `+`), so a
      // sub-account, whose name has one, matches no host.
      bool matchesHost(AccountNumber id, std::string_view label)
      {
         if (!isAccountName(label))
            return false;
         if (!id.isHashed())
            return true;
         return numberedName(id) == label;
      }

      std::optional<AccountNumber> getTargetService(const HttpRequest& req,
                                                    std::string_view   rootHost)
      {
         if (!isSubdomain(req, rootHost))
            return std::nullopt;

         auto label = std::string_view(req.host).substr(0, req.host.size() - rootHost.size() - 1);
         AccountNumber id{label};
         if (!matchesHost(id, label))
            return std::nullopt;
         return id;
      }

      // What a request that the rule between two apps' hosts refuses is
      // answered where there is no socket to answer on (query,
      // hostsRefusal): 403 and the rule's words, as serve answers it.
      // Nothing where the rule lets the request through.
      std::optional<HttpReply> refusedBetweenHosts(const HttpRequest& req,
                                                   std::string_view   rootHost,
                                                   AccountNumber      target)
      {
         if (!http_detail::betweenHosts(req, rootHost, target).refused)
            return std::nullopt;
         std::string_view msg = http_detail::betweenHostsRefusal;
         return HttpReply{.status      = HttpStatus::forbidden,
                          .contentType = "application/json",
                          .body        = std::vector(msg.begin(), msg.end())};
      }

      template <typename T, typename Tables>
      struct TableNumber;
      template <typename T, DbId Db, typename... Ts>
      struct TableNumber<T, DbTables<Db, Ts...>>
          : boost::mp11::mp_find<boost::mp11::mp_list<Ts...>, T>
      {
      };

      bool frozenByOwner(AccountNumber account)
      {
         UniqueKvHandle base{psibase::kvOpen(DbId::service, std::span<const char>{}, KvMode::read)};
         AccountTable   rows{static_cast<KvHandle>(base),
                             psibase::tablePrefix(Accounts::service,
                                                  TableNumber<AccountTable, Accounts::Tables>::value),
                             KvMode::read};
         auto row = rows.getIndex<0>().get(account);
         return row && (row->state & Account::ownerFrozen);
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
      if (frozenByOwner(service))
         return std::nullopt;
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
                                                     "Psibase-Site-Version",
                                                     "Set-Cookie",
                                                     "Vary",
                                                     "X-Content-Type-Options",
                                                     // The reply's body is not the content but a
                                                     // record of the rows that hold it, which the
                                                     // node sends in order (`HttpRows`,
                                                     // gofractally/psibase#2431). The node takes
                                                     // the header off: no client sees it.
                                                     "X-Psibase-Send-Rows"};
      // The list is searched by binary search: a name out of its place
      // would be refused with no other sign.
      static_assert(std::ranges::is_sorted(allowedHeaders));

      // A REFUSAL IN PLAIN WORDS IS PLAIN TEXT, and says that its type is
      // not to be guessed (`X-Content-Type-Options: nosniff`): the words
      // may carry what the request brought (its target), and they are
      // text whatever shows them. The one place that says so for this
      // service's own refusals in words. Its refusals in JSON and its
      // redirects, which have no body, are not made here; a page is no
      // refusal and gets nothing from here.
      HttpReply plainRefusal(HttpStatus status, std::string_view words)
      {
         auto headers = allowCors();
         headers.push_back({"X-Content-Type-Options", "nosniff"});
         return HttpReply{.status      = status,
                          .contentType = "text/plain",
                          .body        = std::vector(words.begin(), words.end()),
                          .headers     = std::move(headers)};
      }

      // SAFETY: nothing is served as an account its owner froze, by
      // whichever address a request came. This refusal is asked ahead of
      // the account's redirect, its registered server, `sites` and its
      // published folder, which a freeze leaves as they were set, and
      // `getServer` names no server for it. The status stays 404: on that
      // status alone a host of client plugins lets go of the account's plugin.
      std::optional<HttpReply> frozenAddressRefusal(AccountNumber account)
      {
         if (!frozenByOwner(account))
            return std::nullopt;
         auto reply = plainRefusal(HttpStatus::notFound,
                                   registeredName(account) +
                                       " is frozen by its owner: its address answers nothing");
         reply.headers.push_back({"Cache-Control", "no-store"});
         return reply;
      }

      // A reply to a request that reached its service through another app's
      // host (`/proxy/<service>/...`, gofractally/psibase#2328) is delivered
      // on that app's origin. The service that answers is not that app, so
      // it may not set a cookie there, and it may not send the browser
      // somewhere else in the app's name.
      //
      // And it is data for that app's page, never a document or code on
      // that app's origin (http_detail::proxiedDataTypes, where the reason
      // is): an answer of another kind is not delivered, and every answer
      // carries the node's own marks (http_detail::proxiedReplyHeaders),
      // which are put in `own`.
      void filterProxiedReply(HttpReply& result, std::vector<HttpHeader>& own, bool picture)
      {
         std::erase_if(result.headers,
                       [](const auto& h)
                       {
                          return h.matches("Set-Cookie") || h.matches("Content-Security-Policy") ||
                                 h.matches("X-Content-Type-Options");
                       });
         auto status = static_cast<std::uint16_t>(result.status);
         auto refuse = [&](HttpStatus with, std::string_view msg)
         {
            auto hdrs = allowCors();
            hdrs.push_back({"Cache-Control", "no-store"});
            result = HttpReply{.status      = with,
                               .contentType = "application/json",
                               .body        = std::vector(msg.begin(), msg.end()),
                               .headers     = std::move(hdrs)};
         };
         // A reply whose body is a record of rows has one, wherever it is
         bool hasBody = !result.body.empty() || HttpHeader::get(result.headers, psibase::sendRowsHeader).has_value();
         // (304 Not Modified is not a redirect: it answers a conditional
         // request, names no other address, and the browser then uses the
         // copy it has. Turned into 502, every picture a page loads through
         // its own host (`/proxy/profiles/avatar/<account>`) broke the
         // second time the browser asked for it. Seen 2026-12-10.)
         if (status >= 300 && status < 400 && status != 304)
         {
            refuse(HttpStatus::badGateway,
                   R"({"error":"the service answered with a redirect, which a proxied request does not follow"})");
         }
         else if (hasBody && !http_detail::isProxiedDataType(result.contentType) &&
                  !(picture && http_detail::isProxiedPictureOnlyType(result.contentType)))
         {
            // An error's words are kept, as words: a service may say why
            // it refuses in a few words sent as text/html (this service's
            // own are text/plain already: plainRefusal). Anything else of
            // a kind that is not data is not delivered.
            if (status >= 400)
               result.contentType = "text/plain";
            else
               refuse(HttpStatus::forbidden,
                      R"({"error":"a reply through /proxy/ is data for the page that asks: the service answered with a document, a script or a type that is not known, which is not delivered on another host"})");
         }
         // What is delivered to a picture element alone must not be given
         // from a browser's cache to a request of another kind for the
         // same address: the browser is told that the answer depends on
         // what the request is for. (One Vary header: a second would
         // replace the service's own.)
         if (http_detail::isProxiedPictureOnlyType(result.contentType))
         {
            auto vary = std::ranges::find_if(result.headers,
                                             [](const auto& h) { return h.matches("Vary"); });
            if (vary == result.headers.end())
               own.push_back({"Vary", "Sec-Fetch-Dest"});
            else if (vary->value != "*")
               vary->value += ", Sec-Fetch-Dest";
         }
         for (auto& header : http_detail::proxiedReplyHeaders(result.contentType))
            own.push_back(std::move(header));
      }

      // How a request reached its service: at the service's own host, or
      // through another host's `/proxy/`, and then whether the browser said
      // it is a picture being drawn.
      enum class Via : std::uint8_t
      {
         direct,
         proxy,
         proxyPicture,
      };
      Via viaOf(std::optional<bool> proxied, std::optional<bool> picture)
      {
         if (!proxied.value_or(false))
            return Via::direct;
         return picture.value_or(false) ? Via::proxyPicture : Via::proxy;
      }

      // `own`: headers of the node's own that no service may set, added
      // after the service's have been checked.
      void sendReplyImpl(AccountNumber           service,
                         std::int32_t            socket,
                         HttpReply&&             result,
                         Via                     via = Via::direct,
                         std::vector<HttpHeader> own = {})
      {
         if (via != Via::direct)
            filterProxiedReply(result, own, via == Via::proxyPicture);
         for (const auto& header : result.headers)
         {
            if (!std::ranges::binary_search(allowedHeaders, header.name))
            {
               abortMessage("service " + service.str() + " attempted to set http header " +
                            header.name);
            }
         }
         for (auto& header : own)
            result.headers.push_back(std::move(header));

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
         // With it: the request is a picture being drawn
         std::optional<bool> picture;
         PSIO_REFLECT(TempPendingRequestRow, socket, owner, prevOwners, proxied, picture)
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
            requests.put({row->socket, row->owner, row->proxied, row->picture});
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
            owned.put({.socket  = row->socket,
                       .owner   = row->owner,
                       .proxied = row->proxied,
                       .picture = row->picture});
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
      Via  via     = Via::direct;
      auto sender  = getSender();
      auto owned   = Temporary{}.open<TempPendingRequestTable>();
      if (auto row = owned.get(socket))
      {
         if (row->owner == sender)
         {
            via = viaOf(row->proxied, row->picture);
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
            okay          = row && row->owner == sender;
            if (okay)
            {
               via = viaOf(row->proxied, row->picture);
               requests.remove(*row);
               to<XHttp>().autoClose(socket, true);
            }
         }
      }
      if (!okay)
      {
         abortMessage(sender.str() + " cannot send a response on socket " + std::to_string(socket));
      }
      sendReplyImpl(sender, socket, std::move(result), via);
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
      // Hosts whose own pages ask nothing through `/proxy/`, and that hold
      // what is every app's rather than one app's: nothing is answered
      // there under that prefix. (The node's own `x-` hosts are not served
      // by this service at all.)
      constexpr AccountNumber hostsWithoutProxy[] = {supervisorService};
      constexpr auto transactService   = AccountNumber{"transact"};
      constexpr auto signInPath        = "/sign-in.html";

      bool isPush(AccountNumber service, std::optional<AccountNumber> server, const HttpRequest& req)
      {
         return req.method == "POST" &&
                (service == transactService || server == RTransact::service) &&
                req.path() == "/push_transaction";
      }

      HttpReply submitRefusal()
      {
         constexpr std::string_view msg =
             R"({"error":"Submit transactions through Home and Supervisor"})";
         return {.status      = HttpStatus::forbidden,
                 .contentType = "application/json",
                 .body        = std::vector(msg.begin(), msg.end()),
                 .headers     = {{"Cache-Control", "no-store"}}};
      }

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
         // The doors of a service's queries: GraphQL text, the same query
         // compiled (pql), and the schema it is compiled against, which is
         // the same for everyone. A guest's host that compiles the text
         // itself asks what it would have asked at `/graphql`.
         bool schema = req.method == "GET" && path == "/pql-schema";
         if (req.method != "POST" && !schema)
            return false;
         if (schema || path == "/pql")
            path = "/graphql";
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
         // The same question for an app whose site is kept in Files (the
         // folder `site` of its account's files): the content id of each
         // named plugin file. As above, it says what a GET of the file
         // says, for names ending in ".wasm", and lists nothing.
         if (app == AccountNumber{"ipfs"})
            return path == "/plugin-ids";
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

      bool declaredOwnAddress(AccountNumber app)
      {
         return HttpServer::Tables(HttpServer::service, KvMode::read)
             .open<OwnAddressTable>()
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

      constexpr auto             vaultService = http_detail::vaultHost;
      // The one address the vault's pages ask through their own host (the
      // record of an account's keys, asked as a prepared query at the
      // signing service's `/pql`: packages/user/Vault/ui/src/cli-login/
      // chain-record.ts). The vault's host holds every account's keys:
      // it answers nothing else under `/proxy/`.
      constexpr std::string_view vaultProxied = "/proxy/auth-sig/pql";
      constexpr std::string_view enteringPath = "/common/enter";
      constexpr std::string_view vaultFrame   = http_detail::vaultEnterFramePath;
      // The last step of a sign-in: the route that is told whether a
      // visitor's cookie stands (http_detail::visitorStandsHeader).
      constexpr std::string_view acceptSessionPath = "/common/accept-session";
      // The supervisor's page that switches an app to another account
      // (gofractally/psibase#2390), and what it is told when the visitor
      // started the navigation to it.
      constexpr std::string_view switchPage     = "/switch.html";
      constexpr std::string_view switchByVisitor = "psibase-visitor";
      // Where a request comes from, who it is served as and whether a page
      // of another app's host may make it: read from the request's headers
      // by functions x-http goes by too (HttpServerRequest.hpp).
      using http_detail::isNavigation;

      AccountNumber frontPageApp()
      {
         auto front =
             HttpServer::Tables(HttpServer::service, KvMode::read).open<FrontPageTable>().get({});
         return front ? front->app : HttpServer::frontPageDefault;
      }

      // Mirrored by `keepsOwnAddress` of packages/user/Home/ui/src/desk.ts, which names the
      // same hosts but for an app that declared: keep the two in step.
      bool keepsOwnAddress(AccountNumber app, std::string_view label)
      {
         return app == supervisorService || app == vaultService || label.starts_with("x-") ||
                app == frontPageApp() || declaredOwnAddress(app);
      }

      bool opensInFrontPage(AccountNumber app, std::string_view root, const HttpRequest& req)
      {
         std::string_view target{req.target};
         if (req.method != "GET" || target.starts_with(HttpServer::commonApiPrefix) ||
             target.starts_with("/proxy/"))
            return false;
         std::string_view label{req.host};
         label.remove_suffix(root.size() + 1);
         return !keepsOwnAddress(app, label);
      }

      bool isTabDocument(const HttpRequest& req)
      {
         auto dest = req.getHeader("sec-fetch-dest");
         return dest && *dest == "document";
      }

      bool isLocalTarget(std::string_view target)
      {
         return !target.empty() && target.size() <= 2048 && target[0] == '/' &&
                !target.starts_with("//") && target.find('\\') == std::string_view::npos &&
                std::ranges::none_of(target,
                                     [](unsigned char c) { return c < 0x20 || c == 0x7f; });
      }

      bool hostPortIsNumber(const HttpRequest& req)
      {
         auto port = hostHeaderPortSuffix(req);
         return port.empty() ||
                (port.size() > 1 && port.size() <= 6 &&
                 std::ranges::all_of(port.substr(1),
                                     [](unsigned char c) { return c >= '0' && c <= '9'; }));
      }

      void variesByDestination(std::vector<HttpHeader>& headers)
      {
         bool found = false;
         for (auto& header : headers)
         {
            if (!header.matches("Vary"))
               continue;
            found = true;
            if (header.value != "*")
               header.value += ", Sec-Fetch-Dest";
         }
         if (!found)
            headers.push_back({"Vary", "Sec-Fetch-Dest"});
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

      // WHO ANSWERS A REQUEST TO `<account>.<host>`, in this order:
      //
      //   0. this service alone, for an account its owner froze
      //      (frozenAddressRefusal), ahead of the account's redirect too;
      //   1. the server the account registered (registerServer). Its
      //      answer is sent with its own headers;
      //   2. the `sites` service: where there is no registered server, or
      //      the registered server has no answer. (Deprecated: it leaves
      //      this list when the last package's site has left it.)
      //   3. the account's PUBLISHED folder in the `ipfs` service
      //      (gofractally/psibase#2431, #3374: the folder the account's
      //      code entry names, while the file store holds it as published;
      //      its name in `serveSite` is `site`, which is no path of the
      //      account's files), where `sites` has nothing at that path for
      //      the account (no answer, or its 404):
      //        - an account with NO registered server: the folder as a
      //          site (`serveSite`: its files, its index pages, and with
      //          `_spa` its `index.html` for a path that names no file);
      //        - an account WITH a registered server that had no answer:
      //          the folder's FILES ONLY (`serveSiteFiles`): a path that
      //          names a file (or a folder's index) is that file, with the
      //          folder's own headers (`_csp`, `_csp-paths`, caching); a
      //          path that names nothing is 404 and NEVER the document, so
      //          a mistyped `/graphql` or a missing JSON answer is never an
      //          HTML 200. A server that wants single-page routing, or
      //          another folder, answers itself with the SDK's
      //          serveSite(request, folder), which is step 1.
      //      `/common/...` is never a file of a site: the file store has
      //      no answer for it on either path.
      //   4. not found: what `sites` said (its "Nothing here yet" page for
      //      a page load), or this service's plain 404.
      //
      // "NO ANSWER" OF A REGISTERED SERVER IS NO REPLY AT ALL. A reply
      // with status 404 is the server's answer and is sent as it is: its
      // body and headers are the app's (a JSON error with status 404), and
      // a server that serves another folder (`serveSite(request,
      // "releases/v7")`) says with its 404 that the path is not in THAT
      // folder: the folder `site` is not a second place to look. The
      // callers pass this function only what `sites` said (a 404 of
      // `sites` does fall through), never a registered server's reply.
      //
      // The file store may not be installed (it is not part of every
      // chain): its query service is asked only if it has code.
      bool siteFallbackApplies(const std::optional<HttpReply>& sitesReply, const HttpRequest& req)
      {
         if (sitesReply && sitesReply->status != HttpStatus::notFound)
            return false;
         if (req.method != "GET" && req.method != "HEAD")
            return false;
         auto code = Native::tables(KvMode::read).open<CodeTable>().get(IpfsSiteInterface::service);
         return code && code->codeHash != Checksum256{};
      }

      // What the file store is sent of a request: its host, method, target
      // and headers, NEVER its body. Only GET and HEAD get this far
      // (siteFallbackApplies, isNavigation); one that carries a body all
      // the same does not have it copied into another call.
      HttpRequest withoutBody(const HttpRequest& req)
      {
         HttpRequest out;
         out.host     = req.host;
         out.method   = req.method;
         out.target   = req.target;
         out.headers  = req.headers;
         return out;
      }

      // Step 4 for a page load that nothing answered: the "Nothing here
      // yet" page, with status 404. It is a file of the shared library
      // (`common-api`'s site). `sites` sent it out of its own rows while
      // the library was kept there, and decided WHEN (Sites.cpp,
      // getDefaultPage). The file is asked of the file store now; when it
      // is shown is what `sites` decided, kept exactly:
      //   - only for a GET or HEAD whose client weighs text/html ABOVE
      //     text/plain (a subresource, fetch() or a CLI sends */* or
      //     nothing and gets the plain 404);
      //   - never for `/common/...` on any host (those are asked as
      //     `common-api`), and never on `sites`' own host;
      //   - never for an account that has an `/index.html` or a proxy in
      //     `sites` (while `sites` exists): it has a site, and a path of
      //     it that names nothing is the plain 404;
      //   - sent with `Vary: Accept, Accept-Encoding` and no ETag: what is
      //     at this address depends on what the client accepts.
      // An account with a `site` folder in Files never gets here: the
      // file store answered (its own 404 for a path that names nothing).
      std::optional<HttpReply> notFoundPage(auto&&             ipfs,
                                            auto&&             sites,
                                            AccountNumber      account,
                                            const HttpRequest& req)
      {
         if (req.method != "GET" && req.method != "HEAD")
            return std::nullopt;
         if (acceptWeight(req.headers, "text", "html") <= acceptWeight(req.headers, "text", "plain"))
            return std::nullopt;
         if (account == HttpServer::commonApiService || account == SystemService::Sites::service)
            return std::nullopt;
         // What `sites` knows of the account is asked of `sites` (its
         // tables are its own): an index page, its own or its proxy's, by
         // the action; a proxy by its query (no action tells it).
         if (sites.isValidPath(account, "/index.html"))
            return std::nullopt;
         {
            std::string query = "{getConfig(account:\"" + account.str() + "\"){proxy}}";
            HttpRequest configQuery;
            // `sites` answers its query on its own host.
            auto own                = registeredName(account) + ".";
            configQuery.host        = SystemService::Sites::service.str() + "." +
                                      (req.host.starts_with(own) ? req.host.substr(own.size()) : req.host);
            configQuery.method      = "POST";
            configQuery.target      = "/graphql";
            configQuery.contentType = "application/graphql";
            configQuery.body        = std::vector<char>(query.begin(), query.end());
            auto config = sites.serveSys(configQuery, std::optional<std::int32_t>{});
            // Anything but "no proxy" said plainly: no page.
            if (!config || config->status != HttpStatus::ok ||
                std::string_view{config->body.data(), config->body.size()}.find(
                    "\"proxy\":\"\"") == std::string_view::npos)
               return std::nullopt;
         }
         auto code = Native::tables(KvMode::read).open<CodeTable>().get(IpfsSiteInterface::service);
         if (!code || code->codeHash == Checksum256{})
            return std::nullopt;
         // Asked as the request was (its host and scheme are in the page's
         // policy, what it accepts decides how the page is sent), but for
         // that page and always in full.
         HttpRequest ask = withoutBody(req);
         ask.target      = "/common/default-pages/index.html";
         std::erase_if(ask.headers, [](const auto& header)
                       { return header.matches("if-none-match") || header.matches("range"); });
         auto page  = ipfs.serveSiteFiles(HttpServer::commonApiService,
                                          std::string{IpfsSiteInterface::siteFolder}, ask);
         if (!page || page->status != HttpStatus::ok)
            return std::nullopt;
         page->status = HttpStatus::notFound;
         std::erase_if(page->headers, [](const auto& header)
                       { return header.matches("etag") || header.matches("vary"); });
         page->headers.push_back({"Vary", "Accept, Accept-Encoding"});
         return page;
      }

      // Step 3 of the list above. `ipfs` is the caller's
      // recurse().to<IpfsSiteInterface>(IpfsSiteInterface::service).
      std::optional<HttpReply> siteFolderReply(auto&&                              ipfs,
                                               AccountNumber                       account,
                                               const std::optional<AccountNumber>& registered,
                                               const HttpRequest&                  req)
      {
         auto folder = std::string{IpfsSiteInterface::siteFolder};
         auto ask    = withoutBody(req);
         // TO DROP THE RULE "where an account's registered server has no
         // answer, the files of its site folder are served" (option A),
         // change ONE line: make the next statement
         //    if (registered) return std::nullopt;
         // Reverting the commit that brought the rule is no longer the
         // way: the action serveSiteFiles stays, the not-found page
         // (notFoundPage) and `/common/*` (common-api has a registered
         // server) are served through it. Dropping the rule this way also
         // takes `/common/*` out of Files: common-api's files would then
         // have to be asked for by name where notFoundPage does.
         // (An account with `sites` registered has no server of its own:
         // its folder is its site, as with none registered.)
         if (registered && *registered != "sites"_a)
            return ipfs.serveSiteFiles(account, folder, ask);
         return ipfs.serveSite(account, folder, ask);
      }
   }  // namespace

   namespace
   {
      // THE VIRTUAL `/graphql` OF A SERVICE THAT ANSWERS PQL.
      //
      // A service that answers pql (a GraphQL query compiled against the
      // schema it publishes: `POST /pql`, `GET /pql-schema`) parses no
      // GraphQL text. A client's host compiles the text itself and asks
      // `/pql`. For what has no host (curl, a script), such a service has
      // a `/graphql` too, and it is here, for all of them: the text is
      // compiled by the one service that has the compiler (GraphqlProxy),
      // the service's `/pql` is asked AS THIS REQUEST WOULD HAVE BEEN
      // (`ask`: the same host, headers and user), and the pssz answer is
      // written as the JSON of a GraphQL response by the same service.
      //
      // nullopt: the request is not for `/graphql`, or the service
      // publishes no schema; it is then the service's own, as it always
      // was.
      //
      // A SERVICE THAT ANSWERS BOTH DOORS (one on its way from text to
      // pql) may have at its own `/graphql` fields its pql schema lacks
      // (Tokens, before it was pql only: `history`, `tokenHistory`,
      // `accepted`). A text that does not compile against the published
      // schema is therefore asked of the service's own `/graphql` as the
      // request came; only a service that has none (no answer, "not
      // found", or something that is no GraphQL response) is answered
      // here with what the compiler said. Without this the virtual door
      // hid those fields from every client, the hosts included, which
      // send such a text here for the same reason (seen 2026-12-10: the
      // Wallet's Activity could not load any account's history).
      //
      // WHETHER A SERVICE PUBLISHES A SCHEMA is asked of it once for each
      // version of its code, and the answer (the schema's bytes, or that
      // there is none) is kept in this node's session database under the
      // hash of that code: a schema is made from the service's types, so
      // it changes when the code does. After the first request, a service
      // with a schema is asked for nothing but the query, and one without
      // is asked nothing at all before its own `/graphql`. A read that
      // fails (any status but 200 and 404) is not an answer and is not
      // kept: that request is the service's own, and the next asks again.
      // (Should a
      // schema ever differ under one code, the service says so when it is
      // sent a query, pql's "compiled for other field definitions", and
      // the schema is fetched again, once.)
      using AskServer = std::function<std::optional<HttpReply>(HttpRequest&&)>;

      // A request to another door of the same host, from the same caller:
      // the headers the request came with, and none of its body.
      HttpRequest doorOf(const HttpRequest& req,
                         std::string_view   method,
                         std::string_view   target,
                         std::string_view   contentType = {},
                         std::vector<char>  body        = {})
      {
         return HttpRequest{.host        = req.host,
                            .method      = std::string{method},
                            .target      = std::string{target},
                            .contentType = std::string{contentType},
                            .headers     = req.headers,
                            .body        = std::move(body)};
      }

      // The bytes of the schema the server publishes; empty: it says it
      // has none (no answer, "not found", or an answer that is no schema).
      // nullopt: the read failed, which says nothing about the service and
      // is not kept.
      //
      // The read is the node's own and carries none of the caller's
      // headers: with them a conditional request (`If-None-Match`) was
      // answered without a body, and "no schema" was kept for the code.
      std::optional<std::vector<char>> publishedSchema(const HttpRequest& req,
                                                       const AskServer&   ask)
      {
         auto reply =
             ask(HttpRequest{.host = req.host, .method = "GET", .target = "/pql-schema"});
         if (!reply || reply->status == HttpStatus::notFound)
            return std::vector<char>{};
         if (reply->status != HttpStatus::ok)
            return std::nullopt;
         if (reply->contentType != "application/octet-stream")
            return std::vector<char>{};
         return std::move(reply->body);
      }

      // A content type without its parameters: `application/json` of
      // `application/json; charset=utf-8`.
      std::string_view mediaType(std::string_view contentType)
      {
         auto type = contentType.substr(0, contentType.find(';'));
         while (!type.empty() && (type.front() == ' ' || type.front() == '\t'))
            type.remove_prefix(1);
         while (!type.empty() && (type.back() == ' ' || type.back() == '\t'))
            type.remove_suffix(1);
         return type;
      }

      HttpReply badGateway(std::string_view message)
      {
         // (The messages are this file's own: nothing in them needs escaping.)
         std::string body = "{\"errors\":[{\"message\":\"" + std::string{message} + "\"}]}";
         return HttpReply{.status      = HttpStatus::badGateway,
                          .contentType = "application/json",
                          .body        = {body.begin(), body.end()},
                          .headers     = allowCors()};
      }

      std::optional<HttpReply> serveVirtualGraphql(AccountNumber      server,
                                                   const HttpRequest& req,
                                                   const AskServer&   ask)
      {
         if (req.method != "POST" && req.method != "GET")
            return std::nullopt;
         if (std::string_view{req.target}.substr(0, req.target.find('?')) != "/graphql")
            return std::nullopt;
         // WHAT IS POSTED HERE AS SOMETHING ELSE THAN A GRAPHQL QUERY is not a
         // query at all: a door of the service's own behind this path (a
         // client's host posts "whatever else" a plugin asks of its service
         // to `/graphql` with its content type as it is; Files' chunk request,
         // `application/x-ipfs-chunk`, is one). It is the service's own, as it
         // always was. (Before this, a service that began to publish a pql
         // schema lost every such door: the request was answered 415 here.)
         const auto posted = mediaType(req.contentType);
         if (req.method == "POST" && req.target.find("?query=") == std::string::npos &&
             posted != "application/graphql" && posted != "application/json")
            return std::nullopt;

         auto code = Native::tables(KvMode::read).open<CodeTable>().get(server);
         if (!code || code->codeHash == Checksum256{})
            return std::nullopt;
         std::optional<PqlSchemaRow> kept;
         PSIBASE_SUBJECTIVE_TX
         {
            kept = HttpServer::Session{}.open<PqlSchemaTable>().get(server);
         }
         auto keep = [&](std::vector<char> schema)
         {
            kept = PqlSchemaRow{.server   = server,
                                .codeHash = code->codeHash,
                                .schema   = std::move(schema)};
            PSIBASE_SUBJECTIVE_TX
            {
               HttpServer::Session{}.open<PqlSchemaTable>().put(*kept);
            }
         };
         if (!kept || kept->codeHash != code->codeHash)
         {
            auto read = publishedSchema(req, ask);
            if (!read)
               return std::nullopt;
            keep(std::move(*read));
         }
         if (kept->schema.empty())
            return std::nullopt;
         // The compiler, if this chain has it (the two are one package;
         // while only this service has been upgraded, there is no
         // virtual path yet).
         auto proxy = Native::tables(KvMode::read).open<CodeTable>().get(GraphqlProxy::service);
         if (!proxy || proxy->codeHash == Checksum256{})
            return std::nullopt;

         for (int attempt = 0;; ++attempt)
         {
            GraphqlProxy::Compiled compiled =
                to<GraphqlProxy>(GraphqlProxy::service).compile(kept->schema, req);
            if (compiled.noSchema)
            {
               // What the service has at `/pql-schema` is no schema.
               keep({});
               return std::nullopt;
            }
            if (compiled.reply)
            {
               if (compiled.notInSchema)
               {
                  auto own = ask(HttpRequest{req});
                  if (own && own->status != HttpStatus::notFound &&
                      own->contentType.starts_with("application/json"))
                     return own;
               }
               return std::move(compiled.reply);
            }

            auto reply = ask(doorOf(req, "POST", "/pql", "application/octet-stream",
                                    std::move(compiled.request)));
            if (!reply)
               return badGateway("the service publishes a pql schema and has no /pql");
            // A refusal of the request itself (not of the query) is the
            // service's to word.
            if (reply->status != HttpStatus::ok)
               return reply;
            if (reply->body.size() == 1 && reply->body[0] == 2)
            {
               // "Compiled for other field definitions": the schema kept
               // is not the one the service has. Fetched again and
               // compiled again, once; a service that says so of the
               // schema it publishes is not asked a third time.
               if (attempt == 0)
               {
                  auto fresh = publishedSchema(req, ask);
                  if (fresh && !fresh->empty() && *fresh != kept->schema)
                  {
                     keep(std::move(*fresh));
                     continue;
                  }
               }
               return badGateway("the service refused the query as compiled for other field "
                                 "definitions than the ones it publishes");
            }
            HttpReply json = to<GraphqlProxy>(GraphqlProxy::service)
                                 .read(kept->schema, compiled.reader, reply->body);
            // The service's own headers (what it lets other origins read)
            // stay on the answer.
            reply->status      = json.status;
            reply->contentType = std::move(json.contentType);
            reply->body        = std::move(json.body);
            return reply;
         }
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

      // A page of one app asking another app's host. Browsers send this
      // host's cookies along when the page asks them to, so the app must
      // not take the cookie as the user speaking: it answers as it would
      // an anonymous caller. A caller that attaches a token itself (the
      // supervisor does) means it. (x-http read the same before it called:
      // such a request is charged to no account.)
      auto user = http_detail::sessionUser(session.user, session.bearer, req);

      // A token being given up (gofractally/psibase#2328): kept as it
      // came, because no service is shown a token, and handed to the one
      // that issued it once the host is known to be that service's.
      std::optional<HttpRequest> givenUp;
      if (session.bearer && req.method == "POST" && req.path() == "/logout")
         givenUp = req;

      // Remove sensitive headers
      http_detail::stripAuthenticationHeaders(req);
      http_detail::stripViaHeader(req);

      // Switching accounts in place (gofractally/psibase#2390) is for a host
      // that an account is entered on: the route is told whether one is,
      // by the cookie, which is this browser's and no script's.
      if (session.user && !session.bearer && req.method == "POST" && req.path() == enteringPath)
         req.headers.push_back(
             {std::string{http_detail::hostSessionHeader}, registeredName(*session.user)});

      // The last step of a sign-in may be asked to leave a visitor's cookie
      // that stands as it is (gofractally/psibase#3532). The route is never
      // shown that cookie, so it is told whether one stands: what the gate
      // below goes by (`session.visitor`, from the one lookup above), read
      // here and nowhere else. Said on every POST to the route, one way or
      // the other, so that the route can tell "none stands" from not having
      // been told. The target is compared as the route itself reads it:
      // the whole of it, with no query. (Not `path()`, which decodes the
      // target and fails the request where an escape is malformed: this
      // is asked of every POST.)
      if (req.method == "POST" && req.target == acceptSessionPath)
         req.headers.push_back(
             {std::string{http_detail::visitorStandsHeader}, session.visitor.empty() ? "0" : "1"});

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

      // Whether this request is the document of a frame that the dock's page
      // (`home`) asks an app's host for: set below, where the source of the
      // request is read, and used where the identity gate is applied.
      bool dockFrameDocument = false;

      // No requests between app subdomains. A link from one app to another
      // is a page navigation and is let through; so is the supervisor's
      // frame, which every app embeds. Everything else a page asks of
      // another app's host is refused: it goes through the page's own host.
      //
      // WHICH requests those are is decided in one place
      // (http_detail::betweenHosts), which x-http asks too, before this
      // service is called: a request refused here is charged to no account.
      // A page of another host is known by the browser's label
      // (`Sec-Fetch-Site: same-site`) or by the Origin it names, either
      // alone. What is let through, and why:
      if (service_opt)
      {
         // One more thing a page of another app may load: the vault's
         // entering frame, as the document of a frame (the entering page
         // on an app's host holds it, gofractally/psibase#2380). That one
         // path of the vault's site and nothing else of it.
         //
         // And the vault's own frame (`/frame.html`), which the supervisor's
         // frame holds under every app's page. It is the supervisor's
         // request, but Safari sends no Referer with it where the
         // supervisor's frame is itself under an app's page (seen on
         // Safari 26: 403, the vault unreachable, the visitor left as a
         // guest), so the source cannot be told there. The document
         // answers only messages from the supervisor's origin, whoever
         // frames it.
         //
         // AND THE DOCK (`home`, packages/user/Home; gofractally/psibase#2444,
         // an experiment): the network's own page that shows each app's
         // page in a frame beside itself. It asks an app's host for ONE
         // thing: the document of that frame (a GET navigation whose
         // destination is a frame). Why that does not weaken the rule:
         // the rule keeps one app's page from reading or changing what
         // the visitor has at another app's host with that host's
         // session. The page that asks for a frame's document cannot
         // read the answer (the frame is another origin's), a GET
         // navigation changes nothing (a link from `www` to an app is
         // the same request and has always been let through), and
         // whether the browser then draws the document is the app's
         // own word (`frame-ancestors` in its policy). Everything the
         // framed page goes on to ask is asked by the app's own page of
         // its own host. Only a page of the dock's host: a frame's
         // document asked for by any other app's page is refused as
         // before, whatever the app's policy says. (The dock's page
         // sends a Referer for this reason: without one the source is
         // not known, and the request is refused.)
         auto between      = http_detail::betweenHosts(req, root, *service_opt);
         dockFrameDocument = between.dockFrame;
         if (between.refused)
         {
            std::string_view msg  = http_detail::betweenHostsRefusal;
            auto             hdrs = allowCors();
            hdrs.push_back({"Cache-Control", "no-store"});
            sendReplyImpl(HttpServer::service, sock,
                          {.status      = HttpStatus::forbidden,
                           .contentType = "application/json",
                           .body        = std::vector(msg.begin(), msg.end()),
                           .headers     = std::move(hdrs)});
            return;
         }
      }

      // A redirect of a host's own row (setRedirect) and of the bare root
      // host to the front page (setFrontPage). TEMPORARY AND NOT KEPT (307,
      // `Cache-Control: no-store`): both rows can change (an app clears or
      // moves its redirect, the network chooses another front page), and
      // a browser that was told "permanent" goes on following the old
      // answer without asking. 307 keeps the method and the body, as 308
      // did. The path and the query are kept (keepTarget).
      auto redirect = [&](const psibase::AccountNumber& subdomain)
      {
         auto loc  = getSiblingUrl(req, std::optional{sock}, subdomain, true);
         auto hdrs = allowCors();
         hdrs.push_back({"Location", loc});
         hdrs.push_back({"Cache-Control", "no-store"});
         HttpReply reply{.status      = HttpStatus::temporaryRedirect,
                         .contentType = "text/html",
                         .headers     = std::move(hdrs)};
         sendReplyImpl(HttpServer::service, sock, std::move(reply));
      };

      // If the root host is requested directly, redirect to the front page
      if (!service_opt)
      {
         // To the app the network chose for its bare name (setFrontPage)
         redirect(frontPageApp());
         return;
      }

      // Subaccounts don't have domain names. This is a defensive check
      // that should never be reached, because the subaccount separator
      // is not allowed in a hostname.
      if (service_opt->subaccount())
      {
         std::string msg = "The resource '" + req.target + "' was not found";
         sendReplyImpl(HttpServer::service, sock, plainRefusal(HttpStatus::notFound, msg));
         return;
      }

      if (auto refusal = frozenAddressRefusal(*service_opt))
      {
         sendReplyImpl(HttpServer::service, sock, std::move(*refusal));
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

      // What is not asked through `/proxy/` at all (the route is below,
      // where the request is handed on; this is first so that nothing
      // else answers such a request, a redirect to the sign-in page
      // included). A reply there is data for a page's script or a
      // picture: a browser that is loading anything else is refused
      // before any service is asked. And the hosts that hold what is
      // every app's (hostsWithoutProxy) answer nothing there.
      if (std::string_view{req.target}.starts_with("/proxy/"))
      {
         auto refuse = [&](HttpStatus status, std::string_view msg)
         {
            auto hdrs = allowCors();
            hdrs.push_back({"Cache-Control", "no-store"});
            sendReplyImpl(HttpServer::service, sock,
                          {.status      = status,
                           .contentType = "application/json",
                           .body        = std::vector(msg.begin(), msg.end()),
                           .headers     = std::move(hdrs)},
                          Via::proxy);
         };
         if (std::ranges::contains(hostsWithoutProxy, *service_opt) ||
             (*service_opt == vaultService && req.path() != vaultProxied))
         {
            refuse(HttpStatus::notFound,
                   R"({"error":"this host answers nothing through /proxy/"})");
            return;
         }
         if (!http_detail::proxiedDestinationAllowed(req))
         {
            refuse(HttpStatus::forbidden,
                   R"({"error":"/proxy/ answers data to a page's script, and pictures: not a page, a frame, a script, a style or a worker"})");
            return;
         }
      }

      const bool opensInFront = opensInFrontPage(*service_opt, root, req);
      auto       answer       = [&](AccountNumber           replier,
                                    HttpReply&&             reply,
                                    Via                     route = Via::direct,
                                    std::vector<HttpHeader> own   = {})
      {
         if (opensInFront)
            variesByDestination(reply.headers);
         sendReplyImpl(replier, sock, std::move(reply), route, std::move(own));
      };
      if (opensInFront && isTabDocument(req) && hostPortIsNumber(req))
      {
         if (!isLocalTarget(req.target))
         {
            auto refusal = plainRefusal(
                HttpStatus::badRequest,
                "This address cannot be opened: its path is malformed or longer than 2048 characters");
            refusal.headers.push_back({"Cache-Control", "no-store"});
            answer(HttpServer::service, std::move(refusal));
            return;
         }
         auto loc = getSiblingUrl(req, std::optional{sock}, frontPageApp(), false);
         loc.pop_back();
         loc += "/@" + registeredName(*service_opt) + req.target;
         auto hdrs = allowCors();
         hdrs.push_back({"Location", loc});
         hdrs.push_back({"Cache-Control", "no-store"});
         answer(HttpServer::service, {.status      = HttpStatus::seeOther,
                                      .contentType = "text/html",
                                      .headers     = std::move(hdrs)});
         return;
      }

      // No app code runs for a request that nobody can be billed for. And an
      // app's page is for an account: someone who has only a passkey (a
      // guest) or only a visitor identity is sent to the sign-in page, where
      // the next step is to make or choose an account. Of a guest's other
      // requests only those that signing up needs are answered
      // (guestMayRequest).
      //
      // An app that made itself public is the exception: it answers whoever
      // comes, and what they ask for is the app's own to pay for.
      //
      // AND THE DOCK'S SESSION SERVES A FRAME OF THE DOCK (2026-12-10; the
      // owner: "I shouldn't have to sign in to every app with a redirect").
      // The session cookie is this host's alone (`__Host-SESSION`), so an
      // app's host has none for somebody who signed in at `home`, and the
      // document of the app's frame was sent to the sign-in page, which no
      // frame shows: one round per app, per account. What every host of the
      // network does receive is the billing identity (`__Secure-VISITOR`:
      // who signed in on this browser, never somebody an app may act for),
      // and that is what the gate is for: "every request is paid for by
      // somebody". So the document of a frame asked for by the dock's page
      // (dockFrameDocument: a GET navigation whose destination is a frame,
      // from `home`'s origin as the browser reports it) is served whenever
      // the request is billable, charged to that identity, AS NOBODY: the
      // service behind the host is told no user, exactly as for what the
      // framed page then loads from its own host (a request that is
      // billable and not a navigation has always been served so; the
      // document adds nothing to what such a browser could already ask
      // for). WHICH billing identity: whichever the browser has. Measured
      // 2026-12-10: after a sign-up it still names the GUEST the passkey was
      // before it had an account (the account's own token replaces it at
      // the next sign-in), which is "billable" as this gate has always read
      // it; an account's name is therefore not required here, and it is the
      // dock, not this service, that shows no app to somebody without an
      // account. What does not change: the app's host gets no session from
      // this (nothing is set); the same address at the top of a tab, or in
      // a frame of any other page, goes to the sign-in page as before; so
      // does the dock's frame for a browser with no billing identity, or
      // whose session at the app's host is a guest's; and what an app's
      // page may DO as the account is the supervisor's to allow, not this
      // service's.
      bool navigation = isNavigation(req);
      bool guestOnly  = !session.user && !session.guest.empty();
      bool dockServed = dockFrameDocument && session.billable();
      if (requireIdentity && !session.user && !gateExempt(service, req) &&
          (!session.billable() || (navigation && !dockServed) ||
           (guestOnly && !guestMayRequest(*service_opt, req))) &&
          !servedSignedOut(*service_opt, req))
      {
         if (navigation)
         {
            // Whether this network has a vault that takes part in entering
            // an app: its site serves the frame the entering page holds.
            // Where it does not (no vault installed, or one from before the
            // entering page), the visitor goes straight to the sign-in page.
            //
            // Only on a host of the form <app>.<root>: the entering page is
            // an app host's page. A visitor on the network's bare name goes
            // to the sign-in page as before.
            auto vaultTakesEntries = [&]
            {
               // A top-level page load only. A page loaded in a frame (the
               // supervisor's prompt frame holds app pages) goes where it
               // went before: the entering page refuses to be framed.
               if (auto dest = req.getHeader("sec-fetch-dest"); dest && *dest != "document")
                  return false;
               std::string root = to<XHttp>().rootHost(req.host);
               if (req.host.size() <= root.size() + 1 || !req.host.ends_with("." + root))
                  return false;
               // ... and only for a target the page will take as the way
               // back (as CommonApi's isLocalPath): any other goes to the
               // sign-in page as before, not to a refusal.
               if (!isLocalTarget(req.target))
                  return false;
               HttpRequest ask;
               ask.host   = vaultService.str() + "." + root;
               ask.method = "HEAD";
               ask.target = std::string{vaultFrame};
               // A site's files are stored compressed and are sent as stored:
               // a request that does not take Brotli is told so (406), which
               // is no "the page is there". This one takes it, as every
               // browser that will load the page does. (gzip too: a page
               // kept in `sites` may be stored so, and `sites` refuses it
               // to a request that does not take it.)
               ask.headers.push_back({"Accept-Encoding", "br, gzip"});
               // Asked as `serve` would answer it (the order stated at
               // siteFallbackApplies): `sites`, then the vault's `site`
               // folder in the file store. The vault's pages are kept
               // there now; asking `sites` alone said "no entering page"
               // on every chain whose vault is in Files, and sent every
               // signed-out visitor to the sign-in page as before #2380.
               auto reply = recurse().to<ServerInterface>("sites"_a).serveSys(
                   ask, std::optional<std::int32_t>{}, std::optional<AccountNumber>{});
               if (siteFallbackApplies(reply, ask))
               {
                  if (auto site = recurse()
                                      .to<IpfsSiteInterface>(IpfsSiteInterface::service)
                                      .serveSite(vaultService, std::string{IpfsSiteInterface::siteFolder}, ask))
                     reply = std::move(site);
               }
               return reply && reply->status == HttpStatus::ok;
            };
            std::string loc;
            if (vaultTakesEntries())
            {
               // The entering page, on this app's own host: it holds the
               // vault's frame, goes to the sign-in page from there and is
               // returned to (gofractally/psibase#2380). Every browser takes
               // this step; nothing here looks at which browser asks.
               loc = std::string{enteringPath} + "?path=" + percentEncode(req.target);
            }
            else
            {
               loc = getSiblingUrl(req, std::optional{sock}, supervisorService, false);
               loc.pop_back();  // getSiblingUrl ends with '/'
               loc += signInPath;
               loc += "?app=" + registeredName(*service_opt) + "&path=" + percentEncode(req.target);
            }
            auto hdrs = allowCors();
            hdrs.push_back({"Location", loc});
            hdrs.push_back({"Cache-Control", "no-store"});
            answer(HttpServer::service, {.status      = HttpStatus::found,
                                         .contentType = "text/html",
                                         .headers     = withAnonCookie(std::move(hdrs))});
         }
         else
         {
            std::string_view msg  = R"({"error":"sign-in required"})";
            auto             hdrs = allowCors();
            hdrs.push_back({"Cache-Control", "no-store"});
            answer(HttpServer::service, {.status      = HttpStatus::unauthorized,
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
         std::string body = user ? "{\"account\":\"" + registeredName(*user) + "\"}" : "{\"account\":null}";
         auto        hdrs = allowCors();
         hdrs.push_back({"Cache-Control", "no-store"});
         sendReplyImpl(HttpServer::service, sock,
                       {.status      = HttpStatus::ok,
                        .contentType = "application/json",
                        .body        = std::vector(body.begin(), body.end()),
                        .headers     = user ? std::move(hdrs) : withAnonCookie(std::move(hdrs))});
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
      bool                       picture     = false;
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
                           .headers     = allowCors()},
                          Via::proxy);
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
         if (!matchesHost(other, name) ||
             name.starts_with("x-") || path.starts_with(HttpServer::commonApiPrefix) ||
             path.starts_with(proxyPrefix))
         {
            notFound();
            return;
         }
         auto refusedAsFrozen = [&](AccountNumber account)
         {
            auto refusal = frozenAddressRefusal(account);
            if (refusal)
               sendReplyImpl(HttpServer::service, sock, std::move(*refusal), Via::proxy);
            return refusal.has_value();
         };
         if (refusedAsFrozen(other))
            return;
         // A service that only redirects (the home page's name) is asked
         // where it is served.
         if (auto dest = getRedirect(other))
         {
            other = *dest;
            if (refusedAsFrozen(other))
               return;
         }
         req.headers.push_back(
             {std::string{http_detail::viaHeader}, registeredName(*service_opt)});
         req.target = std::move(path);
         req.host   = registeredName(other) + "." + root;
         service    = other;
         proxied    = true;
         picture    = http_detail::isProxiedPictureRequest(req);
      }

      auto via = [&] { return !proxied ? Via::direct : picture ? Via::proxyPicture : Via::proxy; };

      // First check the registered server
      auto                     registered = getServer(service);
      if (isPush(service, registered, req))
      {
         auto from = [&](std::string_view account)
         {
            auto url = getSiblingUrl(req, std::optional{sock}, AccountNumber{account}, false);
            url.pop_back();
            return url;
         };
         if (!http_detail::maySubmit(req, proxied, root.empty(), from))
         {
            sendReplyImpl(HttpServer::service, sock, submitRefusal(), via());
            return;
         }
      }
      std::optional<HttpReply> result;
      psibase::AccountNumber   server;

      auto owned = Temporary{getReceiver()}.open<TempPendingRequestTable>();

      auto checkServer = [&](psibase::AccountNumber srv)
      {
         server = srv;
         owned.put({.socket  = sock,
                    .owner   = server,
                    .proxied = proxied ? std::optional{true} : std::nullopt,
                    .picture = picture ? std::optional{true} : std::nullopt});
         return recurse().to<ServerInterface>(server).serveSys(
             req, std::optional{sock}, proxied ? std::optional<AccountNumber>{} : user);
      };

      if (registered)
      {
         // A service that answers pql has a `/graphql` too, which is here
         // (serveVirtualGraphql): the text is compiled, and its `/pql` is asked as
         // this request would have been. Any other request, and every
         // request of a service without a pql schema, is the service's own.
         server = *registered;
         auto translated = serveVirtualGraphql(
             server, req,
             [&](HttpRequest&& asked)
             {
                return recurse().to<ServerInterface>(server).serveSys(
                    asked, std::optional<std::int32_t>{},
                    proxied ? std::optional<AccountNumber>{} : user);
             });
         if (translated)
         {
            owned.put({.socket  = sock,
                       .owner   = server,
                       .proxied = proxied ? std::optional{true} : std::nullopt,
                       .picture = picture ? std::optional{true} : std::nullopt});
            result = std::move(translated);
         }
         else
            result = checkServer(*registered);
      }

      // A registered server's OWN answer stands, whatever its status: its
      // 404 is an answer (siteFallbackApplies). `sites` is not such a
      // server even where an account has it registered as one (the
      // installer registers it for a package that dropped its own
      // server): what `sites` says is step 2, and its 404 falls through.
      bool serverAnswered = registered && *registered != "sites"_a && result.has_value();

      // Otherwise, check the sites service
      if (!registered || (!result && owned.get(sock)))
      {
         result = checkServer("sites"_a);
      }

      // Then the account's `site` folder in the file store (the order is
      // stated at siteFallbackApplies). Where that has nothing either,
      // what `sites` said stands.
      if (owned.get(sock) && !serverAnswered && siteFallbackApplies(result, req))
      {
         if (auto site = siteFolderReply(recurse().to<IpfsSiteInterface>(IpfsSiteInterface::service), service,
                                         registered, req))
            result = std::move(site);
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
            // The supervisor's switching page (gofractally/psibase#2390)
            // switches at once only if the visitor started the navigation
            // that loaded it; otherwise it shows a button. A browser says
            // so in `Sec-Fetch-User: ?1`, which no page can set, and the
            // page cannot see its own request: the node tells it, in a
            // Server-Timing entry of this response, which only the
            // document it loads can read (its navigation timing) and
            // which is nowhere afterwards. The page is never kept, or a
            // kept copy would say what an earlier visit's request said.
            std::vector<HttpHeader> own;
            if (service_opt && *service_opt == supervisorService && req.method == "GET" &&
                req.path() == switchPage)
            {
               auto dest = req.getHeader("sec-fetch-dest");
               auto user = req.getHeader("sec-fetch-user");
               // Only a navigation from a page of this network: a pressed
               // link on any other website also has the visitor's
               // activation, and is not the visitor choosing an account.
               auto site    = req.getHeader("sec-fetch-site");
               bool ourPage = site && (*site == "same-origin" || *site == "same-site");
               std::erase_if(result->headers,
                             [](const auto& h) { return h.matches("Cache-Control"); });
               result->headers.push_back({"Cache-Control", "no-store"});
               if (dest && *dest == "document" && user && *user == "?1" && ourPage)
                  own.push_back({"Server-Timing", std::string{switchByVisitor}});
            }
            answer(server, std::move(*result), via(), std::move(own));
         }
         else if (req.method == "OPTIONS")
         {
            sendReplyImpl(server, sock,
                          {.status = HttpStatus::ok,
                           .headers = http_detail::defaultPreflightHeaders()},
                          via());
         }
         else if (auto page = notFoundPage(recurse().to<IpfsSiteInterface>(IpfsSiteInterface::service),
                                           recurse().to<SystemService::Sites>(SystemService::Sites::service), service, req))
         {
            answer(server, std::move(*page), via());
         }
         else
         {
            std::string msg = "The resource '" + req.target + "' was not found";
            answer(server, plainRefusal(HttpStatus::notFound, msg), via());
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
      // page's cookie is not expected here: the socket's owner attaches a
      // token. Should a request ever arrive with one, it is read as serve
      // reads it: a cookie on a request that names another origin is
      // nobody's.)
      auto session = sessionOf(req, recurse());
      auto user    = http_detail::sessionUser(session.user, session.bearer, req);
      http_detail::stripAuthenticationHeaders(req);

      auto root        = to<XHttp>().rootHost(req.host);
      auto service_opt = getTargetService(req, root);
      // NO REQUESTS BETWEEN APP SUBDOMAINS, on this road as on serve's
      // (gofractally/psibase#3424). A query over the events socket is a
      // request of the page that opened the socket. x-events keeps that
      // page's origin and names it here in `Origin`: the one thing of
      // this request that says where it comes from, and nothing a
      // client's message can set. So the query is held to the rule a
      // request of that page is held to, by the same one place
      // (http_detail::betweenHosts), and refused in the same words,
      // whatever token it carries. A socket that names no page (a client
      // that is no browser) brings no Origin and is not what the rule is
      // about, as its own request is not. (Of what the rule lets through,
      // only the sources reach this road: the frame documents and the
      // links are navigations, which a query is not.)
      if (service_opt)
      {
         if (auto refusal = refusedBetweenHosts(req, root, *service_opt))
            return refusal;
         if (auto refusal = frozenAddressRefusal(*service_opt))
            return refusal;
      }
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
      auto                     registered = getServer(service);
      if (isPush(service, registered, req))
         return submitRefusal();
      if (registered)
      {
         // The virtual `/graphql` of a service that answers pql, as in serve
         result = serveVirtualGraphql(
             *registered, req,
             [&](HttpRequest&& asked)
             {
                return recurse().to<ServerInterface>(*registered)
                    .serveSys(asked, std::optional<std::int32_t>{}, user);
             });
         if (!result)
            result = recurse().to<ServerInterface>(*registered)
                         .serveSys(req, std::optional<std::int32_t>{}, user);
      }
      bool serverAnswered = registered && *registered != "sites"_a && result.has_value();
      if (!result)
         result = recurse().to<ServerInterface>("sites"_a)
                      .serveSys(req, std::optional<std::int32_t>{}, user);
      // The same order as serve (stated at siteFallbackApplies)
      if (!serverAnswered && siteFallbackApplies(result, req))
      {
         if (auto site = siteFolderReply(recurse().to<IpfsSiteInterface>(IpfsSiteInterface::service), service,
                                         registered, req))
            result = std::move(site);
      }
      return result;
   }

   std::optional<HttpReply> HttpServer::hostsRefusal(HttpRequest req, AccountNumber target)
   {
      check(getSender() == XHttp::service, "Wrong sender");
      auto root = to<XHttp>().rootHost(req.host);
      // The host of the service asked, as its own page names it: the
      // account's name, which for a long name is not the spelling of its
      // number. (No such account: no page is its own.)
      std::string label = target.str();
      if (target.isHashed())
      {
         if (auto name = numberedName(target))
            label = std::move(*name);
      }
      req.host = label + "." + root;
      return refusedBetweenHosts(req, root, target);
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

      std::string siblingUrlHost = registeredName(destination);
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
      // A redirect leads to a host, and a sub-account has none: `+` is in
      // no host's label, so `<primary>+N.<root>` is taken for the bare
      // root and answered with a redirect to the front page. The sender's
      // own pages were then out of reach through its host, and where the
      // sender was the front page itself the two answers sent a browser
      // from one to the other without end.
      check(!destination.subaccount(), "Subaccounts do not have domain names");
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

   void HttpServer::setOwnAddress(bool ownAddress)
   {
      auto sender = getSender();
      check(!sender.subaccount(), "Subaccounts do not have domain names");
      auto table = Tables{getReceiver()}.open<OwnAddressTable>();
      if (ownAddress)
         table.put(OwnAddressRow{.account = sender});
      else
         table.erase(sender);
   }

   bool HttpServer::hasOwnAddress(AccountNumber app)
   {
      return declaredOwnAddress(app);
   }

   void HttpServer::clearRedirect()
   {
      auto table = Tables{getReceiver()}.open<RedirectTable>();
      table.erase(getSender());
   }
}  // namespace SystemService

PSIBASE_DISPATCH(SystemService::HttpServer)
