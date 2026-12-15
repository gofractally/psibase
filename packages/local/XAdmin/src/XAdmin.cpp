#include <services/local/XAdmin.hpp>

#include <algorithm>
#include <charconv>
#include <chrono>
#include <psibase/HttpHeaders.hpp>
#include <psibase/dispatch.hpp>
#include <psio/json.hpp>
#include <psio/json_value.hpp>
#include <services/local/XDb.hpp>
#include <services/local/XHttp.hpp>
#include <services/local/XPeers.hpp>
#include <services/system/HttpServer.hpp>
#include <services/system/RTransact.hpp>
#include <services/system/Transact.hpp>

#include "AdminLogin.hpp"

using namespace psibase;
using namespace LocalService;
using namespace SystemService;

namespace LocalService
{
   namespace
   {
      bool incrementRefCount(CodeRefCountTable& refsTable,
                             const Checksum256& codeHash,
                             std::uint8_t       vmType,
                             std::uint8_t       vmVersion)
      {
         auto count = CodeRefCountRow{codeHash, vmType, vmVersion, 0};
         if (auto row = refsTable.get(count.key()))
         {
            count = *row;
         }
         ++count.numRefs;
         check(count.numRefs != 0, "Integer overflow");
         refsTable.put(count);
         return count.numRefs > 1;
      }

      void decrementRefCount(CodeRefCountTable& refsTable,
                             CodeByHashTable&   codeTable,
                             const Checksum256& codeHash,
                             std::uint8_t       vmType,
                             std::uint8_t       vmVersion)
      {
         auto prevCount = refsTable.get(std::tuple(codeHash, vmType, vmVersion));
         check(prevCount.has_value(), "Missing reference count");
         if (--prevCount->numRefs)
            refsTable.put(*prevCount);
         else
         {
            refsTable.remove(*prevCount);
            codeTable.erase(std::tuple(codeHash, vmType, vmVersion));
         }
      }

      std::vector<char> toVec(std::string_view body)
      {
         return std::vector(body.begin(), body.end());
      }

      struct AdminAccountOp
      {
         AccountNumber account;
         bool          admin = true;
         PSIO_REFLECT(AdminAccountOp, account, admin)
      };

      struct LoginReply
      {
         std::string access_token;
         std::string token_type = "bearer";
      };
      PSIO_REFLECT(LoginReply, access_token, token_type)

      // The same for an admin session, whose token is short-lived:
      // `expires` (seconds since 1970) says when to ask again.
      struct SessionLoginReply
      {
         std::string   access_token;
         std::string   token_type = "bearer";
         std::uint32_t expires    = 0;
      };
      PSIO_REFLECT(SessionLoginReply, access_token, token_type, expires)

      // The body of POST /shutdown. Each member may be left out: false.
      struct ShutdownRequest
      {
         std::optional<bool> restart;
         std::optional<bool> force;
         std::optional<bool> soft;
      };
      PSIO_REFLECT(ShutdownRequest, restart, force, soft);

      struct PsinodeShutdownArgs
      {
         std::optional<std::vector<std::string>> restart;
         bool                                    soft = false;
         std::optional<MicroSeconds>             deadline;
      };
      PSIO_REFLECT(PsinodeShutdownArgs, restart, soft, deadline)

      void initRefCounts()
      {
         auto refs      = XAdmin{}.open<CodeRefCountTable>();
         auto codeTable = Native::subjective(KvMode::read).open<CodeTable>();
         PSIBASE_SUBJECTIVE_TX
         {
            if (refs.getIndex<0>().empty())
            {
               for (auto row : codeTable.getIndex<0>())
               {
                  incrementRefCount(refs, row.codeHash, row.vmType, row.vmVersion);
               }
            }
         }
      }

      bool chainIsBooted()
      {
         auto mode   = KvMode::read;
         auto prefix = std::span<const char>();
         auto native = Native::Tables{to<XDb>().open(DbId::native, prefix, mode), mode};
         auto row    = native.open<StatusTable>().get({});
         return row && row->head;
      }

      std::optional<std::string> getEnv(const std::string& name)
      {
         // A read needs no section: outside one it is a read of what was
         // published last and takes no lock (gofractally/psibase#2276).
         auto native   = Native::session(KvMode::read);
         auto envTable = native.open<EnvTable>();
         auto env      = envTable.get(name);
         if (env)
            return std::move(env->value);
         else
            return {};
      }

      SocketEndpoint getEndpoint(std::int32_t socket)
      {
         auto native = Native::session(KvMode::read);
         auto row    = native.open<SocketTable>().get(socket);
         check(row.has_value(), "Missing socket row");
         check(std::holds_alternative<HttpSocketInfo>(row->info), "Wrong socket type");
         const auto& info = std::get<HttpSocketInfo>(row.value().info);
         check(info.endpoint.has_value(), "Missing endpoint for socket");
         return std::move(*info.endpoint);
      }

      // WHERE A CONNECTION COMES FROM MAKES NOBODY AN ADMIN, with one
      // exception: the UNIX socket of a TEST node, one started with
      // --insecure-test-mode, whose vault says so (`development`;
      // AdminLogin::development, the test the start refusal uses). On every
      // other node an admin is a passkey's session, the token it gives, or
      // an appointed chain account: no network address (loopback included),
      // no header of a proxy and no password sent with a request is one.
      // A request that was forwarded is not the socket's own.
      //
      // BEFORE THIS RUN OF THE NODE HAS STARTED ITS SESSION the one who asks
      // is the node itself: it loads its own services' files through this
      // service's check (psinode-http, `initialize_database`) before
      // startSession runs, and it opens no listener until after. What says
      // that the session has started is the row startSession always puts
      // in a table that is empty at every start of the node.
      bool sessionStarted()
      {
         return XAdmin{}.open<AdminOptionsTable>().get({}).has_value();
      }

      // THE VAULT IS ASKED EACH TIME HERE, and not the record of the
      // session's start (AdminRunRow, which XAdmin::isTestNode reads):
      // whose the socket is has to follow the vault. A test node whose
      // vault is locked while it runs (POST /vault/lock) stops taking its
      // socket for an admin, and a chain in the tester becomes a test
      // node's when its vault is unlocked, which a test does after the
      // session has started.
      bool isAdminSocket(std::optional<std::int32_t> socket, bool forwarded)
      {
         if (!socket || forwarded)
            return false;
         if (!std::holds_alternative<LocalEndpoint>(getEndpoint(*socket)))
            return false;
         return !sessionStarted() || AdminLogin::development();
      }

      bool parseOptionValue(std::string_view value, const bool& default_)
      {
         if (value == "yes" || value == "true" || value == "on" || value == "1")
            return true;
         else if (value == "no" || value == "false" || value == "off" || value == "0")
            return false;
         else
            return default_;
      }

      bool parseOption(std::string_view name, std::string_view arg, bool& result)
      {
         if (arg.starts_with(name))
         {
            arg.remove_prefix(name.size());
            if (arg.empty())
            {
               result = true;
               return true;
            }
            else if (arg.starts_with('='))
            {
               result = parseOptionValue(arg.substr(1), false);
               return true;
            }
         }
         return false;
      }

      bool parseOption(std::string_view name, auto& iter, auto end, bool& result)
      {
         if (iter != end && parseOption(name, *iter, result))
         {
            ++iter;
            return true;
         }
         else
         {
            return false;
         }
      }

      bool parseOption(std::string_view name, auto& iter, auto end, std::vector<std::string>& value)
      {
         auto pos = iter;
         if (pos == end)
            return false;
         if (!pos->starts_with(name))
            return false;

         auto arg = std::string_view{*pos}.substr(name.size());
         if (arg.empty())
         {
            ++pos;
            if (pos == end)
               return false;
            value.push_back(std::string(*pos));
         }
         else if (name.size() == 2)
         {
            value.push_back(std::string(arg));
         }
         else if (arg.starts_with('='))
         {
            value.push_back(std::string(arg.substr(1)));
         }
         else
         {
            return false;
         }
         ++pos;

         iter = pos;
         return true;
      }
      bool parseOption(std::string_view name1,
                       std::string_view name2,
                       auto&            iter,
                       auto             end,
                       auto&            value)
      {
         return parseOption(name1, iter, end, value) || parseOption(name2, iter, end, value);
      }

      bool parseOption(const psio::json_value& opt, bool default_)
      {
         if (auto* b = opt.as_bool())
            return *b;
         else if (auto* s = opt.as_string())
         {
            return parseOptionValue(*s, default_);
         }
         return default_;
      }
      std::uint32_t parseOption(const psio::json_value& opt, std::uint32_t default_)
      {
         if (auto* n = opt.as_number())
         {
            if (auto i = n->as_uint64(); i && *i <= std::numeric_limits<std::uint32_t>::max())
               return static_cast<std::uint32_t>(*i);
         }
         else if (auto* s = opt.as_string())
         {
            std::uint32_t result;
            const char*   p   = s->data();
            const char*   end = s->data() + s->size();
            auto          res = std::from_chars(p, end, result);
            if (res.ec == std::errc{} && res.ptr == end)
               return result;
         }
         return default_;
      }

      std::string parseOption(const psio::json_value& opt, std::string default_)
      {
         if (auto* s = opt.as_string())
         {
            return *s;
         }
         return default_;
      }

      template <typename T>
      std::vector<T> parseOptionList(const psio::json_value& opt, const std::vector<T>& default_)
      {
         std::vector<T> result;
         if (auto* l = opt.as_array())
         {
            for (const auto& item : *l)
            {
               result.push_back(parseOption(item, T{}));
            }
         }
         else
         {
            return default_;
         }
         return result;
      }

      template <typename T>
      T parseOptionList(const psio::json_value& opt, const T& default_)
      {
         if (auto* l = opt.as_array())
         {
            if (!l->empty())
               return parseOption(l->back(), default_);
            else
               return default_;
         }
         else
         {
            return parseOption(opt, default_);
         }
      }

      std::optional<std::string> guessUrl(const psio::json_value& listen, std::string&& host)
      {
         std::string   proto;
         std::uint16_t port;
         if (auto* l = listen.as_array())
         {
            for (const auto& item : *l)
            {
               if (auto* o = item.as_object())
               {
                  std::string   newProto;
                  std::uint32_t newPort = 0;
                  for (const auto& [key, value] : *o)
                  {
                     if (key == "protocol")
                     {
                        newProto = parseOption(value, std::string());
                     }
                     else if (key == "port")
                     {
                        newPort = parseOption(value, static_cast<std::uint32_t>(65536));
                     }
                  }
                  if ((newProto == "http" || newProto == "https") && newPort < 65536)
                  {
                     if (newPort == 0)
                     {
                        if (newProto == "http")
                           newPort = 80;
                        else if (newProto == "https")
                           newPort = 443;
                     }

                     proto = std::move(newProto);
                     port  = newPort;
                     if (proto == "https")
                        break;
                  }
               }
            }
         }
         if (proto.empty())
            return {};
         else
            return proto + "://" + std::move(host) + ':' + std::to_string(port);
      }

      // What the admin login needs to know of the node's listeners
      struct Listeners
      {
         // An http or https listener, on any address
         bool tcp = false;
         // A listener of any kind, the UNIX socket among them
         bool any = false;
         // The port of the first https listener
         std::optional<std::uint32_t> httpsPort;
      };

      Listeners listeners(const psio::json_value& listen)
      {
         Listeners result;
         if (auto* l = listen.as_array())
         {
            for (const auto& item : *l)
            {
               auto* protocol = item.find("protocol");
               if (!protocol)
                  continue;
               auto name = parseOption(*protocol, std::string());
               result.any = true;
               if (name != "http" && name != "https")
                  continue;
               result.tcp = true;
               if (name == "https" && !result.httpsPort)
               {
                  std::uint32_t port = 443;
                  if (auto* p = item.find("port"))
                     port = parseOption(*p, port);
                  result.httpsPort = port ? port : 443;
               }
            }
         }
         return result;
      }

      // Where the admin page is, for a message to the operator
      std::string adminUrl(const Listeners& listen, const std::vector<std::string>& hosts)
      {
         std::string url = "https://" + XAdmin::service.str() + ".";
         url += hosts.empty() ? std::string("<the node's host name>") : hosts.front();
         if (listen.httpsPort && *listen.httpsPort != 443)
            url += ":" + std::to_string(*listen.httpsPort);
         url += "/";
         if (!listen.httpsPort)
            url += " (this node has no https listener of its own: through whatever serves "
                   "TLS for it)";
         return url;
      }

      // The configuration document in HostConfigRow::config. psinode
      // defines its content; this service passes it through, any JSON.
      struct PsinodeConfig
      {
         psio::json_value host;
         // psinode writes it; a test chain's document has only `host`
         std::optional<psio::json_value> service;
         psio::json_value*               hostOption(std::string_view key) { return host.find(key); }
         psio::json_value::object*       serviceConfig()
         {
            if (service)
               if (auto* config = service->find("config"))
                  return config->as_object();
            return nullptr;
         }
         std::vector<std::string> serviceArgv()
         {
            if (service)
            {
               if (auto* argv = service->find("argv"))
               {
                  if (auto* arr = argv->as_array())
                  {
                     std::vector<std::string> result;
                     for (const auto& arg : *arr)
                     {
                        if (auto* s = arg.as_string())
                           result.push_back(*s);
                        else
                           return {};
                     }
                     return result;
                  }
               }
            }
            return {};
         }
         PSIO_REFLECT(PsinodeConfig, host, service)
      };

      // The result of /config merges the host psinode config with the AdminOptions row
      std::string readConfig()
      {
         AdminOptionsRow adminOpts;
         PsinodeConfig   json;
         PSIBASE_SUBJECTIVE_TX
         {
            HostConfigRow hostConfig = Native::session().open<HostConfigTable>().get({}).value();
            json                     = psio::from_ijson<PsinodeConfig>(hostConfig.config);
            adminOpts = XAdmin{}.open<AdminOptionsTable>().get({}).value_or(AdminOptionsRow{});
         }
         psio::json_value::object result;
         if (auto* host = json.host.as_object())
         {
            for (auto& [key, value] : *host)
            {
               // Rename host options that conflict with ours.
               // Note that we preserve the service defined options here,
               // because they are used by the UI, which is part of this
               // service. Unknown host options will not be displayed and
               // will be round-tripped unmodified.
               if (key == "hosts" || key == "peers")
                  continue;
               else if (psio::reflect<AdminOptionsRow>::index_of(key).has_value() ||
                        // In the unlikely event that the host has a option that
                        // begins with "host.", writeConfig should not remove it
                        key.starts_with("host."))
                  key = "host." + key;
               result.emplace_back(std::move(key), std::move(value));
            }
         }
         result.emplace_back("p2p", adminOpts.p2p);
         result.emplace_back(
             "hosts", psio::json_value::array(adminOpts.hosts.begin(), adminOpts.hosts.end()));
         result.emplace_back(
             "peers", psio::json_value::array(adminOpts.peers.begin(), adminOpts.peers.end()));
         return psio::to_ijson(psio::json_value{std::move(result)});
      }

      // The strings of a JSON array of strings; aborts for anything else
      std::vector<std::string> stringList(const psio::json_value& value)
      {
         auto* items = value.as_array();
         check(items != nullptr, "Expected an array of strings");
         std::vector<std::string> result;
         for (const auto& item : *items)
         {
            auto* s = item.as_string();
            check(s != nullptr, "Expected an array of strings");
            result.push_back(*s);
         }
         return result;
      }

      void writeConfig(std::span<const char> config)
      {
         PSIBASE_SUBJECTIVE_TX
         {
            auto            table      = Native::session().open<HostConfigTable>();
            HostConfigRow   hostConfig = table.get({}).value();
            AdminOptionsRow adminConfig{};
            auto            json    = psio::from_ijson<psio::json_value>(config);
            auto*           members = json.as_object();
            check(members != nullptr, "Expected a configuration object");
            psio::json_value::object host;
            psio::json_value::object service;
            for (auto& [key, value] : *members)
            {
               if (key == "p2p")
               {
                  if (const bool* b = value.as_bool())
                  {
                     adminConfig.p2p = *b;
                     service.emplace_back(std::move(key), std::string(*b ? "on" : "off"));
                  }
               }
               else if (key == "hosts")
               {
                  adminConfig.hosts = stringList(value);
                  service.emplace_back("host", std::move(value));
               }
               else if (key == "peers")
               {
                  adminConfig.peers = stringList(value);
                  service.emplace_back("peer", std::move(value));
               }
               else
               {
                  if (key.starts_with("host."))
                     key = key.substr(5);

                  host.emplace_back(std::move(key), std::move(value));
               }
            }
            psio::json_value serviceJson{psio::json_value::object{}};
            serviceJson.set("config", std::move(service));
            hostConfig.config = psio::to_ijson(
                PsinodeConfig{.host = std::move(host), .service = std::move(serviceJson)});
            table.put(hostConfig);
            XAdmin{}.open<AdminOptionsTable>().put(adminConfig);
         }
      }

      // `refused`: set when the request names an account by a cookie and
      // may not act on it (see below); the account is then not looked at.
      AuthResult checkAuthChain(const HttpRequest&          req,
                                std::optional<std::int32_t> socket,
                                bool&                       refused)
      {
         if (chainIsBooted())
         {
            auto session = to<RTransact>().getSession(req);
            if (session.user)
            {
               // A token in the Authorization header was put there by the
               // caller (a tool, the command line, a page that holds it).
               // A session cookie is added by the browser to whatever any
               // page of this network asks of this host, so it is an
               // admin's authority under the rule of the admin's own
               // cookie: a plain read, or a request from the admin's pages.
               if (session.bearer || AdminLogin::cookieMayAct(req))
                  return Auth::Account{*session.user};
               refused = true;
            }
            else
            {
               if (!XAdmin{}.open<AdminAccountTable>().getIndex<0>().empty())
               {
                  return Auth::Unauthenticated{{"Bearer realm=\"psibase\""}};
               }
            }
         }
         return Auth::Unauthenticated{};
      }

      struct Authenticator
      {
         std::vector<HttpHeader> challenges;
         bool                    hasUser = false;
         bool                    operator()(Auth::Account&& account)
         {
            hasUser = true;
            return XAdmin{}.open<AdminAccountTable>().get(account.value).has_value();
         }
         bool operator()(Auth::LocalUsername&& username)
         {
            hasUser = true;
            return true;
         }
         bool operator()(Auth::Unauthenticated&& unauth)
         {
            for (auto& challenge : unauth.challenges)
            {
               challenges.push_back({"WWW-Authenticate", std::move(challenge)});
            }
            return false;
         }
         bool add(AuthResult&& result) { return std::visit(*this, std::move(result)); }
         std::optional<HttpReply> getError() &&
         {
            if (hasUser)
               return HttpReply{.status      = HttpStatus::forbidden,
                                .contentType = "text/html",
                                .body        = toVec("Not authorized")};
            else
               return HttpReply{.status      = HttpStatus::unauthorized,
                                .contentType = "text/html",
                                .body        = toVec("Not authorized"),
                                .headers     = std::move(challenges)};
         }
      };

      // WHERE THE CHAIN'S BOOT STANDS, for the admin page (GET /boot). A chain
      // is booted by a first block and a list of transactions after it;
      // the first block names the hash of each (`Transact::startBoot`), the
      // chain's record keeps the ones still to run, and the last of them
      // ends the list (`finishBoot`). Until then the chain takes nothing
      // else. The page that sends them holds them in memory only, so what
      // the NODE says here is what a page that was loaded again, or that
      // lost an answer, goes by.
      struct BootState
      {
         // The node has a chain (a first block)
         bool chain = false;
         // Every transaction of its boot has run
         bool finished = false;
         // How many of the boot's transactions have not run
         std::uint32_t left = 0;
         PSIO_REFLECT(BootState, chain, finished, left)
      };

      BootState bootState()
      {
         BootState state;
         state.chain = chainIsBooted();
         if (!state.chain)
            return state;
         // The chain's db service gives a service its own rows only, so
         // this is read with the node's own open, as the chain's native
         // tables are: one row of transact's, the record of the boot.
         auto prefix = psio::encode(psio::key{}, Transact::service);
         auto rows   = ExternTables<TransactStatusTable>{
             UniqueKvHandle{psibase::kvOpen(DbId::service, prefix, KvMode::read)}, KvMode::read};
         auto status = rows.open<TransactStatusTable>().get({});
         if (status && status->bootTransactions)
            state.left = static_cast<std::uint32_t>(status->bootTransactions->size());
         // (No record at all: a chain whose boot was one block.)
         state.finished = !status || !status->bootTransactions;
         return state;
      }

      struct ServiceFlags
      {
         std::string isPrivileged  = "0";
         std::string isReplacement = "0";
         PSIO_REFLECT(ServiceFlags, isPrivileged, isReplacement)
      };
   }  // namespace

   void XAdmin::startSession()
   {
      check(getSender() == XHttp::service, "Wrong sender");
      bool                       isBooted = chainIsBooted();
      std::optional<std::string> setupMessage;
      // Forget the direct admin's passkey: only ever from the command line,
      // so that it shows in how the node was started.
      bool        resetPasskey = false;
      // What the vault says as the session starts, for AdminRunRow: a test
      // node's vault is unlocked before this runs, and a vault that is not
      // unlocked by now is a passkey's.
      const bool  development = AdminLogin::development();
      Listeners   listen;
      std::string adminPage;
      std::vector<std::string> unknownKeys;
      PSIBASE_SUBJECTIVE_TX
      {
         resetPasskey = false;
         unknownKeys.clear();
         HostConfigRow hostConfig = Native::session().open<HostConfigTable>().get({}).value();
         auto          json       = psio::from_ijson<PsinodeConfig>(hostConfig.config);

         AdminOptionsRow adminOpts{};
         if (auto* hosts = json.hostOption("hosts"))
         {
            adminOpts.hosts = parseOptionList(*hosts, std::vector<std::string>());
         }
         if (auto* peers = json.hostOption("peers"))
         {
            adminOpts.peers = parseOptionList(*peers, std::vector<std::string>());
         }
         if (auto* config = json.serviceConfig())
         {
            for (const auto& [key, value] : *config)
            {
               if (key == "p2p")
               {
                  adminOpts.p2p = parseOptionList(value, false);
               }
               else if (key == "host")
               {
                  adminOpts.hosts = parseOptionList(value, std::vector<std::string>());
               }
               else if (key == "peer")
               {
                  adminOpts.peers = parseOptionList(value, std::vector<std::string>());
               }
               else
               {
                  // A key of the config file that nobody knows does not
                  // stop the node (gofractally/psibase#2389): it is said
                  // once, below, and the node leaves the line in the file
                  // when it rewrites it. (An unknown argument of the
                  // command line still stops the node: see below.)
                  unknownKeys.push_back(key);
               }
            }
         }
         {
            // Buffer list options that should hide config file options
            AdminOptionsRow cli;
            auto            opts = json.serviceArgv();
            auto            iter = opts.begin();
            auto            end  = opts.end();
            while (iter != end)
            {
               if (!parseOption("-o", "--host", iter, end, cli.hosts) &&
                   !parseOption("--peer", iter, end, cli.peers) &&
                   !parseOption("--p2p", iter, end, adminOpts.p2p) &&
                   !parseOption(AdminLogin::resetOption, iter, end, resetPasskey))
               {
                  abortMessage(std::format("Unknown option: {}", *iter));
               }
            }
            if (!cli.hosts.empty())
               adminOpts.hosts = std::move(cli.hosts);
            if (!cli.peers.empty())
               adminOpts.peers = std::move(cli.peers);
         }
         if (!isBooted && adminOpts.peers.empty())
         {
            std::string message = "Node is not connected to any psibase network.";
            if (!adminOpts.hosts.empty())
            {
               std::string xAdminSubdomain = XAdmin::service.str() + "." + adminOpts.hosts.front();
               if (auto* listen = json.hostOption("listen"))
               {
                  if (auto url = guessUrl(*listen, std::move(xAdminSubdomain)))
                  {
                     message += " Visit '" + *url + "' for node setup.";
                  }
               }
            }
            setupMessage = std::move(message);
         }
         else
         {
            setupMessage.reset();
         }
         listen = Listeners{};
         if (auto* option = json.hostOption("listen"))
            listen = listeners(*option);
         adminPage = adminUrl(listen, adminOpts.hosts);
         open<AdminOptionsTable>().put(adminOpts);
         open<AdminRunTable>().put({.listens = listen.any, .development = development});
      }
      // Before anything is forgotten: the reset is refused on a node whose
      // vault is made (AdminLogin::resetRefusal says why).
      if (resetPasskey)
      {
         if (auto refusal = AdminLogin::resetRefusal())
            abortMessage(*refusal);
      }
      auto loginMessage = AdminLogin::onStart(resetPasskey);
      // A node that can be reached at all has a passkey or the means to
      // enrol one, or it does not start, with a message that says what to
      // do. The reset comes first: with no password it ends here. On a
      // UNIX socket too: the socket is nobody's way in (a proxy that serves
      // https in front of it is how a browser reaches the admin page), so
      // such a node would run with no admin and no way to make one. A test
      // node is let through (startRefusal). A node with no listener (the
      // tester's) is reached by nobody.
      if (listen.any)
      {
         if (auto help = AdminLogin::startRefusal(resetPasskey, adminPage))
            abortMessage(*help);
      }
      recurse().to<XPeers>().onConfig();
      if (loginMessage)
      {
         to<XHttp>().log(loginMessage->first, std::move(loginMessage->second));
      }
      if (setupMessage)
      {
         to<XHttp>().log(LogMessage::Severity::notice, std::move(*setupMessage));
      }
      for (const auto& key : unknownKeys)
      {
         to<XHttp>().log(LogMessage::Severity::warning,
                         std::format("Unknown option in the config file: {} (ignored; the line "
                                     "is kept)",
                                     key));
      }
   }

   AdminOptionsRow XAdmin::options()
   {
      auto sender = getSender();
      check(sender == XHttp::service || sender == XPeers::service, "Wrong sender");
      return open<AdminOptionsTable>().get({}).value_or(AdminOptionsRow{});
   }

   bool XAdmin::isTestNode()
   {
      check(getSender() == XHttp::service, "Wrong sender");
      // One read, and nothing asked of the vault: x-http asks on every
      // request of a node on which no admin has set the gate. No row: the
      // session has not started. Not listening: a node nobody can reach
      // (the tester's: startSession, where the start rule makes the same
      // exception).
      auto run = open<AdminRunTable>().get({});
      return !run || !run->listens || run->development;
   }

   // Returns nullopt on success, an appropriate error on failure
   std::optional<HttpReply> XAdmin::checkAuth(const HttpRequest&          req,
                                              std::optional<std::int32_t> socket)
   {
      if (isAdminSocket(socket, !forwardedFor(req).empty()))
         return {};

      Authenticator authenticator;
      HttpRequest   subrequest{.host        = req.host,
                               .method      = req.method,
                               .target      = req.target,
                               .contentType = req.contentType,
                               .headers     = req.headers};

      bool cookieRefused = false;
      if (authenticator.add(checkAuthChain(subrequest, socket, cookieRefused)))
         return std::nullopt;
      // Known, and not allowed: forbidden rather than asked to sign in
      if (cookieRefused)
         authenticator.hasUser = true;
      // Last, so that nothing above gives a different answer than before:
      // the direct admin's session (see AdminLogin.cpp for its rule).
      if (AdminLogin::authorizes(req))
         return std::nullopt;
      // And what the admin page presents to the other local services
      if (AdminLogin::tokenAuthorizes(req))
         return std::nullopt;

      auto refusal = std::move(authenticator).getError();
      // The admin page, on another local service's host, has to be able
      // to read the refusal to know that its token must be renewed.
      if (refusal && !req.host.starts_with(XAdmin::service.str() + "."))
      {
         for (auto& header : adminCors(req))
            refusal->headers.push_back(std::move(header));
      }
      return refusal;
   }

   bool XAdmin::isAdmin(std::optional<AccountNumber>          account,
                        std::optional<std::int32_t>           socket,
                        std::vector<std::optional<IPAddress>> forwarded)
   {
      if (account)
      {
         if (*account == XAdmin::service)
            return true;
         if (open<AdminAccountTable>().get(*account).has_value())
            return true;
      }
      return isAdminSocket(socket, !forwarded.empty());
   }

   namespace
   {
      // The admin page's request for a person's keys (HandoverRequestRow).
      struct HandoverQuery
      {
         std::string account;
         std::string state;
         PSIO_REFLECT(HandoverQuery, account, state)
      };
      constexpr std::int64_t handoverLastsUs = std::int64_t{10} * 60 * 1'000'000;
      std::int64_t handoverNowUs()
      {
         return std::chrono::duration_cast<std::chrono::microseconds>(
                    std::chrono::system_clock::now().time_since_epoch())
             .count();
      }
      // 16 to 64 characters of A-Z a-z 0-9 _ -
      bool handoverState(std::string_view state)
      {
         if (state.size() < 16 || state.size() > 64)
            return false;
         return std::ranges::all_of(state, [](char c) {
            return (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') ||
                   c == '_' || c == '-';
         });
      }
      // Readable by a page of the supervisor's origin of this network (the
      // sign-in page) and by no other: its origin by name, never `*`, and
      // nothing said of credentials.
      std::vector<HttpHeader> handoverCors(const HttpRequest& req)
      {
         std::vector<HttpHeader> headers;
         for (auto& h : allowCors(req, AccountNumber{"supervisor"}))
         {
            if (h.matches("Access-Control-Allow-Origin"))
               headers.push_back(std::move(h));
         }
         if (!headers.empty())
         {
            headers.push_back({"Access-Control-Allow-Methods", "GET"});
            headers.push_back({"Vary", "Origin"});
         }
         return headers;
      }
   }  // namespace

   std::optional<HttpReply> XAdmin::serveSys(HttpRequest req, std::optional<std::int32_t> socket)
   {
      check(getSender() == XHttp::service, "Wrong sender");

      auto target = req.path();
      if (target.starts_with("/native/"))
      {
         if (auto reply = checkAuth(req, socket))
            return reply;

         // The node answers these itself, and only a request that this
         // service said is an admin's (AdminSocketRow, nativeTables.hpp).
         if (socket)
         {
            PSIBASE_SUBJECTIVE_TX
            {
               Native::session().open<AdminSocketTable>().put({*socket});
            }
         }
         return {};
      }
      else if (target.starts_with("/admin-login/"))
      {
         // Open to a visitor with no authority: this is how one is gained.
         return AdminLogin::serve(req, [&] { return !checkAuth(req, socket).has_value(); });
      }
      else if (target == "/vault" || target.starts_with("/vault/"))
      {
         // The node's vault. Who may ask what is AdminLogin's to say; a
         // caller that is no admin at all gets the admin check's refusal.
         std::optional<HttpReply> refusal;
         bool                     asked = false;
         auto reply = AdminLogin::serveVault(req, [&] {
            asked   = true;
            refusal = checkAuth(req, socket);
            return !refusal.has_value();
         });
         if (asked && refusal)
            return refusal;
         return reply;
      }
      else if (target == "/config")
      {
         if (auto reply = checkAuth(req, socket))
            return reply;

         if (req.method == "GET")
         {
            auto config = readConfig();
            return HttpReply{
                .status      = HttpStatus::ok,
                .contentType = "application/json",
                .body        = std::vector(config.begin(), config.end()),
            };
         }
         else if (req.method == "PUT")
         {
            if (req.contentType != "application/json")
            {
               return HttpReply{
                   .status      = HttpStatus::unsupportedMediaType,
                   .contentType = "text/html",
                   .body        = toVec("Content-Type must be application/json\n"),
               };
            }
            writeConfig(req.body);
            recurse().to<XPeers>().onConfig();
            return HttpReply{
                .status = HttpStatus::ok,
            };
         }
         else
         {
            return HttpReply::methodNotAllowed(req);
         }
      }
      else if (target == "/handover/pending")
      {
         // OPEN TO ANYBODY, and it says one thing: whether this exact pair
         // is the request the admin page has out now. The network's
         // sign-in page asks it, from a browser this host may otherwise be
         // closed to, before it offers anything on a link's word. No body,
         // and the same answer for a pair that never was, one that was
         // replaced, one that is finished and one that ran out. Readable by
         // a page of the supervisor's origin and of no other; no
         // credentials are taken or wanted.
         if (req.method == "OPTIONS")
            return HttpReply{.headers = handoverCors(req)};
         if (req.method != "GET")
            return HttpReply::methodNotAllowed(req);
         auto asked   = req.query<HandoverQuery>();
         bool pending = false;
         PSIBASE_SUBJECTIVE_TX
         {
            auto row = open<HandoverRequestTable>().get({});
            pending  = row && !asked.account.empty() && !asked.state.empty() &&
                      row->account == asked.account && row->state == asked.state &&
                      row->expires > handoverNowUs();
         }
         auto headers = handoverCors(req);
         headers.push_back({"Cache-Control", "no-store"});
         return HttpReply{.status  = pending ? HttpStatus::noContent : HttpStatus::notFound,
                          .headers = std::move(headers)};
      }
      else if (target == "/handover/begin" || target == "/handover/finish")
      {
         if (auto reply = checkAuth(req, socket))
            return reply;
         if (req.method != "POST")
            return HttpReply::methodNotAllowed(req);
         if (target == "/handover/finish")
         {
            PSIBASE_SUBJECTIVE_TX
            {
               auto table = open<HandoverRequestTable>();
               if (auto row = table.get({}))
                  table.remove(*row);
            }
            return HttpReply{.status = HttpStatus::noContent};
         }
         if (req.contentType != "application/json")
         {
            return HttpReply{
                .status      = HttpStatus::unsupportedMediaType,
                .contentType = "text/html",
                .body        = toVec("Content-Type must be application/json\n"),
            };
         }
         auto body = psio::from_ijson<HandoverQuery>(req.body);
         if (AccountNumber{body.account} == AccountNumber{} ||
             AccountNumber{body.account}.str() != body.account || !handoverState(body.state))
         {
            return HttpReply{
                .status      = HttpStatus::badRequest,
                .contentType = "text/plain",
                .body = toVec("a request names an account and a value of 16 to 64 characters of A-Z a-z 0-9 _ -\n"),
            };
         }
         PSIBASE_SUBJECTIVE_TX
         {
            // (The newest takes the place of the one before: one row.)
            open<HandoverRequestTable>().put({.account = body.account,
                                              .state   = body.state,
                                              .expires = handoverNowUs() + handoverLastsUs});
         }
         return HttpReply{.status = HttpStatus::noContent};
      }
      else if (target == "/boot")
      {
         if (auto reply = checkAuth(req, socket))
            return reply;
         if (req.method != "GET")
            return HttpReply::methodNotAllowed(req);
         HttpReply reply{.contentType = "application/json",
                         .headers     = {{"Cache-Control", "no-store"}}};
         psio::to_ijson(bootState(), reply.body);
         return reply;
      }
      else if (target == "/shutdown")
      {
         if (auto reply = checkAuth(req, socket))
            return reply;

         if (req.method != "POST")
         {
            return HttpReply::methodNotAllowed(req);
         }
         if (req.contentType != "application/json")
         {
            return HttpReply{
                .status      = HttpStatus::unsupportedMediaType,
                .contentType = "text/html",
                .body        = toVec("Content-Type must be application/json\n"),
            };
         }
         auto body = psio::from_ijson<ShutdownRequest>(req.body);
         PSIBASE_SUBJECTIVE_TX
         {
            auto now = std::chrono::time_point_cast<MicroSeconds>(std::chrono::steady_clock::now())
                           .time_since_epoch();

            PsinodeShutdownArgs args{
                .restart  = std::nullopt,
                .soft     = body.soft.value_or(false),
                .deadline = body.force.value_or(false) ? now : now + std::chrono::seconds{10}};
            if (body.restart.value_or(false))
            {
               HostConfigRow hostConfig = Native::session().open<HostConfigTable>().get({}).value();
               auto          opts       = psio::from_ijson<PsinodeConfig>(hostConfig.config);
               args.restart             = opts.serviceArgv();
               // A restart from the admin page is not the operator asking
               // again for the passkey to be forgotten.
               std::erase_if(*args.restart,
                             [](const std::string& arg)
                             {
                                return arg == AdminLogin::resetOption ||
                                       arg.starts_with(std::string{AdminLogin::resetOption} + "=");
                             });
            }
            PendingShutdownRow row{.args = psio::to_ijson(args)};

            auto table = Native::session(KvMode::readWrite).open<PendingShutdownTable>();
            table.put(row);
         }
         return HttpReply{};
      }
      else if (target.starts_with("/services/"))
      {
         if (auto reply = checkAuth(req, socket))
            return reply;

         auto service = AccountNumber{std::string_view{target}.substr(10)};
         if (service == AccountNumber{})
         {
            return {};
         }
         if (req.method == "PUT")
         {
            initRefCounts();
            if (req.contentType != "application/wasm")
            {
               return HttpReply{
                   .status      = HttpStatus::unsupportedMediaType,
                   .contentType = "text/html",
                   .body        = toVec("Content-Type must be application/wasm\n"),
               };
            }
            auto codeHash        = sha256(req.body.data(), req.body.size());
            auto refsTable       = open<CodeRefCountTable>();
            auto native          = Native::subjective(KvMode::readWrite);
            auto codeByHashTable = native.open<CodeByHashTable>();
            auto codeTable       = native.open<CodeTable>();
            auto parsedFlags     = req.query<ServiceFlags>();
            auto flags           = std::uint64_t{0};
            if (parsedFlags.isPrivileged == "1")
            {
               flags |= CodeRow::isPrivileged;
            }
            if (parsedFlags.isReplacement == "1")
            {
               flags |= CodeRow::isReplacement;
            }
            PSIBASE_SUBJECTIVE_TX
            {
               auto account = codeTable.get(service);
               if (!account)
               {
                  account.emplace();
                  account->codeNum = service;
               }

               constexpr std::uint8_t vmType    = 0;
               constexpr std::uint8_t vmVersion = 0;

               if (vmType == account->vmType && vmVersion == account->vmVersion &&
                   codeHash == account->codeHash && flags == account->flags)
                  return HttpReply{};

               // decrement old reference count
               if (account->codeHash != Checksum256{})
               {
                  decrementRefCount(refsTable, codeByHashTable, account->codeHash, account->vmType,
                                    account->vmVersion);
               }

               account->codeHash  = codeHash;
               account->flags     = flags;
               account->vmType    = vmType;
               account->vmVersion = vmVersion;
               codeTable.put(*account);

               if (!incrementRefCount(refsTable, codeHash, vmType, vmVersion))
               {
                  CodeByHashRow code_obj{.codeHash  = account->codeHash,
                                         .vmType    = account->vmType,
                                         .vmVersion = account->vmVersion,
                                         .code{req.body.begin(), req.body.end()}};
                  codeByHashTable.put(code_obj);
               }
            }
            return HttpReply{};
         }
         else if (req.method == "GET")
         {
            auto native          = Native::subjective(KvMode::read);
            auto codeByHashTable = native.open<CodeByHashTable>();
            auto codeTable       = native.open<CodeTable>();
            PSIBASE_SUBJECTIVE_TX
            {
               if (auto account = codeTable.get(service))
               {
                  auto code = codeByHashTable.get(
                      std::tuple(account->codeHash, account->vmType, account->vmVersion));
                  check(code.has_value(), "CodeByHashRow is missing");
                  return HttpReply{.contentType = "application/wasm",
                                   .body{code->code.begin(), code->code.end()}};
               }
               else
               {
                  return {};
               }
            }
         }
         else if (req.method == "DELETE")
         {
            initRefCounts();
            // MUST delete all data to avoid exposing node secrets to on-chain services
         }
         return HttpReply::methodNotAllowed(req);
      }
      else if (target.starts_with("/packages/"))
      {
         if (target.find("/.") != std::string_view::npos)
            return {};
         if (req.method != "GET")
            return HttpReply::methodNotAllowed(req);
         auto datadir = getEnv("PSIBASE_DATADIR");
         if (datadir)
         {
            auto path = std::move(*datadir);
            path += target;
            HttpReply result{.status = HttpStatus::ok};
            if (target.ends_with(".psi"))
            {
               result.contentType = "application/zip";
            }
            else if (target.ends_with(".json"))
            {
               result.contentType = "application/json";
            }
            else
            {
               return {};
            }
            auto body = psibase::readFile(path);
            if (!body)
               return {};
            result.body    = std::move(*body);
            result.headers = allowCors(req, AccountNumber{"config"});
            return result;
         }
      }
      else if (target == "/admin_accounts")
      {
         if (auto reply = checkAuth(req, socket))
            return reply;

         auto adminAccounts = open<AdminAccountTable>();
         if (req.method == "POST")
         {
            if (req.contentType != "application/json")
            {
               return HttpReply{
                   .status      = HttpStatus::unsupportedMediaType,
                   .contentType = "text/html",
                   .body        = toVec("Content-Type must be application/json\n"),
               };
            }
            auto op = psio::from_ijson<AdminAccountOp>(req.body);
            PSIBASE_SUBJECTIVE_TX
            {
               if (op.admin)
               {
                  adminAccounts.put({op.account});
               }
               else
               {
                  adminAccounts.erase(op.account);
               }
            }
            return HttpReply{};
         }
         else if (req.method == "GET")
         {
            std::vector<AccountNumber> result;
            PSIBASE_SUBJECTIVE_TX
            {
               result.clear();
               for (auto row : adminAccounts.getIndex<0>())
               {
                  result.push_back(row.account);
               }
            }
            HttpReply reply{
                .contentType = "application/json",
            };
            psio::to_ijson(result, reply.body);
            return reply;
         }
         else
         {
            return HttpReply::methodNotAllowed(req);
         }
      }
      else if (target == "/admin_login")
      {
         if (auto reply = checkAuth(req, socket))
            return reply;

         // A POST: a token is made and recorded here, which a GET does not
         // do.
         if (req.method != "POST")
         {
            return HttpReply::methodNotAllowed(req);
         }

         if (!chainIsBooted())
         {
            return HttpReply{
                .status      = HttpStatus::serviceUnavailable,
                .contentType = "text/html",
                .body        = toVec("Node is not connected to any psibase network."),
            };
         }

         HttpReply reply{.contentType = "application/json"};
         if (auto session = AdminLogin::sessionOf(req))
         {
            // A request that carries an admin session gets a token that
            // ends with it: ten minutes at most, and retired when the
            // session is signed out or reset. (It would otherwise be good
            // for 30 days whatever became of the session.)
            auto issued = to<RTransact>().loginFor(to<XHttp>().rootHost(req.host),
                                                   session->chainTokenSeconds);
            AdminLogin::rememberChainToken(session->id, issued.id, issued.exp);
            reply.headers.push_back({"Cache-Control", "no-store"});
            psio::to_ijson(SessionLoginReply{.access_token = std::move(issued.token),
                                             .expires = static_cast<std::uint32_t>(issued.exp)},
                           reply.body);
            return reply;
         }
         psio::to_ijson(LoginReply{to<RTransact>().login(to<XHttp>().rootHost(req.host))},
                        reply.body);
         return reply;
      }
      return {};
   }
}  // namespace LocalService

PSIBASE_DISPATCH(LocalService::XAdmin)
