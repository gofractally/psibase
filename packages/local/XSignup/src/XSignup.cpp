#include <services/local/XSignup.hpp>

#include <SignupPages.hpp>

#include <algorithm>
#include <format>
#include <map>
#include <psibase/HttpHeaders.hpp>
#include <psibase/base64.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/verifier.hpp>
#include <psio/json_value.hpp>
#include <psio/to_hex.hpp>
#include <services/local/XAdmin.hpp>
#include <services/local/XDb.hpp>
#include <services/local/XHttp.hpp>
#include <services/local/XKeys.hpp>
#include <services/local/XTimer.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/RTransact.hpp>
#include <services/system/Transact.hpp>

using namespace psibase;
using namespace LocalService;
using namespace SystemService;
using AuthSig::SubjectPublicKeyInfo;

namespace
{
   constexpr auto supervisor     = AccountNumber{"supervisor"};
   constexpr auto signInPage     = "/sign-in.html";
   constexpr auto authRequestTtl = std::chrono::minutes(10);
   // How long a signed creation transaction stays valid, counted from the
   // time of the head block it was signed at (x-keys; the chain's time, not
   // this computer's clock): the most a signer may give a transaction that
   // is not sequenced, since the chain accepts an expiration at most
   // `hashWindow` after the time of the block that takes it
   // (gofractally/psibase#2512). The browser sends the transaction at once.
   // One that waited longer is refused as expired and makes no account: the
   // browser asks again for the same name, which is still held for it, and
   // is given a transaction signed anew.
   constexpr auto creationSeconds = static_cast<std::uint32_t>(hashSignAhead.count());
   constexpr auto          devProvider     = "dev";
   constexpr auto          devProviderLabel = "Development sign-in (no identity check)";
   // How long a recovery grant lasts once a provider sign-in has earned it
   constexpr auto          recoveryGrantTtl = std::chrono::minutes(10);
   // An account list is exactly this long: the browser pads it, so that its
   // size does not show how many accounts it holds.
   constexpr std::size_t   accountListSize = 4096;
   // The most a write of one may take: the list and a signature as hex, a
   // public key of any supported kind, a version, and the JSON around them.
   // Anything longer is refused before it is parsed.
   constexpr std::size_t   maxListWriteBody = 2 * accountListSize + 1024;
   // A passkey has one list (one locator comes from its root secret). A few
   // more are allowed so that a change in how the locator is derived does not
   // strand anyone; it caps what one identity can keep here at 16 KiB.
   constexpr std::size_t   maxListsPerGuest = 4;
   // A list is written when an account is added to or dropped from a passkey,
   // with up to three tries when two devices write at once: a handful in a
   // sitting. Twenty attempts in ten minutes is far above that, and keeps the
   // signature checks one identity can ask for to one every thirty seconds.
   constexpr std::uint32_t maxListWritesPerWindow = 20;
   constexpr auto          listWriteWindow        = std::chrono::minutes(10);
   // Shorter names are sold by the name market; the accounts service
   // refuses them here (MIN_ALLOWED_ACCOUNT_LENGTH in Accounts.cpp).
   constexpr std::size_t minAccountNameLength = 8;

   // The vault's pages are the only ones that finalise a sign-up.
   constexpr auto vault = AccountNumber{"vault"};
   // A ticket lives this long after the last step of its sign-up.
   constexpr auto ticketTtl = std::chrono::minutes(60);
   // One guest session keeps this many tickets; the oldest goes first.
   constexpr std::size_t maxTicketsPerGuest = 8;
   // How long the creation transaction of a finalise stays valid, counted
   // as `creationSeconds` is. The node pushes it itself, at once; it is
   // given all a signer may give, for a chain whose next block is slow.
   constexpr auto finaliseSeconds = static_cast<std::uint32_t>(hashSignAhead.count());
   // How long a creation is awaited, and so how long a finalise request is
   // held: the name is held for the ticket that long as well. It leaves ten
   // seconds after the transaction has expired, so that when the wait ends
   // without an account there will be none from that transaction. The
   // ticket lives on: the page's next finalise signs a new transaction.
   constexpr auto finaliseAwait = std::chrono::seconds(finaliseSeconds + 10);
   // Held finalise requests are looked at this often.
   constexpr auto finalisePollInterval = std::chrono::milliseconds(500);
   // The most finalise requests held at once. One more is answered
   // `not-confirmed` at once; its ticket lives on and can ask again.
   constexpr std::size_t maxHeldFinalise = 64;
   // A ticket, a name and two public keys as hex are well under this.
   constexpr std::size_t maxFinaliseBody = 4096;
   // How long a provider is waited for when the browser has come back from
   // it for a ticket: the browser waits meanwhile, in a navigation.
   constexpr auto providerWait = std::chrono::seconds(15);
   // The most tickets whose provider step is not complete that are kept at
   // once, whoever made them: /begin makes one for anybody who asks. One
   // more takes the place of the one that expires first.
   constexpr std::uint32_t maxStartedTickets = 4096;
   // An app, a path and a provider's name are well under this.
   constexpr std::size_t maxBeginBody = 4096;
   // What a new account is given on a network that funds its new accounts
   // (WELCOME_BALANCE in packages/user/Genesis): with less than this left,
   // the creation is certain to fail, and is not tried.
   constexpr std::uint64_t welcomeBalance = 100 * 10000;

   TimePointUSec wallNow()
   {
      return std::chrono::time_point_cast<MicroSeconds>(std::chrono::system_clock::now());
   }

   MonotonicTimePointUSec monotonicNow()
   {
      return std::chrono::time_point_cast<MicroSeconds>(std::chrono::steady_clock::now());
   }

   // Whether this node has a chain. Without one there are no accounts to
   // ask the chain's services about.
   bool chainIsBooted()
   {
      auto mode   = KvMode::read;
      auto prefix = std::span<const char>();
      auto native = Native::Tables{to<XDb>().open(DbId::native, prefix, mode), mode};
      auto row    = native.open<StatusTable>().get({});
      return row && row->head;
   }

   // Lowercase, to match what browsers and RTransact's guest ids use.
   std::string hexOf(std::span<const char> bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       result;
      result.reserve(bytes.size() * 2);
      for (unsigned char b : bytes)
      {
         result += digits[b >> 4];
         result += digits[b & 15];
      }
      return result;
   }

   std::string sha256Hex(std::string_view text)
   {
      auto hash = sha256(text.data(), text.size());
      return hexOf({reinterpret_cast<const char*>(hash.data()), hash.size()});
   }

   std::string randomToken()
   {
      char bytes[32];
      raw::getRandom(bytes, sizeof(bytes));
      return hexOf(bytes);
   }

   std::string formEncode(std::initializer_list<std::pair<std::string_view, std::string_view>> fields)
   {
      constexpr std::string_view hex = "0123456789ABCDEF";
      std::string                out;
      auto                       append = [&](std::string_view text)
      {
         for (unsigned char c : text)
         {
            if (std::isalnum(c) || c == '-' || c == '.' || c == '_' || c == '~')
               out += static_cast<char>(c);
            else
            {
               out += '%';
               out += hex[c >> 4];
               out += hex[c & 0xf];
            }
         }
      };
      for (const auto& [key, value] : fields)
      {
         if (!out.empty())
            out += '&';
         append(key);
         out += '=';
         append(value);
      }
      return out;
   }

   std::string codeChallenge(std::string_view verifier)
   {
      auto hash = sha256(verifier.data(), verifier.size());
      return toBase64Url({reinterpret_cast<const char*>(hash.data()), hash.size()});
   }

   // ------------------------------------------------------------- config

   SignupConfig readConfig()
   {
      SignupConfig config;
      PSIBASE_SUBJECTIVE_TX
      {
         config = XSignup{}.open<SignupConfigTable>().get({}).value_or(SignupConfig{});
      }
      return config;
   }

   // Fills the fields an operator may leave out for a built-in provider.
   SignupProvider withDefaults(SignupProvider p)
   {
      auto def = [](std::optional<std::string>& field, std::string_view value)
      {
         if (!field)
            field = std::string{value};
      };
      if (p.name == "x")
      {
         def(p.label, "X");
         def(p.authorize_url, "https://x.com/i/oauth2/authorize");
         def(p.token_url, "https://api.x.com/2/oauth2/token");
         def(p.user_url, "https://api.x.com/2/users/me");
         def(p.scope, "users.read tweet.read");
         def(p.id_field, "data.id");
         def(p.handle_field, "data.username");
         def(p.token_auth, "basic");
      }
      else if (p.name == "github")
      {
         def(p.label, "GitHub");
         def(p.authorize_url, "https://github.com/login/oauth/authorize");
         def(p.token_url, "https://github.com/login/oauth/access_token");
         def(p.user_url, "https://api.github.com/user");
         def(p.scope, "read:user");
         def(p.id_field, "id");
         def(p.handle_field, "login");
         def(p.token_auth, "post");
      }
      def(p.label, p.name);
      def(p.token_auth, "post");
      return p;
   }

   bool usable(const SignupProvider& p)
   {
      return p.client_id && p.client_secret && p.authorize_url && p.token_url && p.user_url &&
             p.id_field && p.handle_field && p.scope;
   }

   std::optional<SignupProvider> findProvider(const SignupConfig& config, std::string_view name)
   {
      for (const auto& p : config.providers)
      {
         if (p.name == name)
         {
            auto full = withDefaults(p);
            if (usable(full))
               return full;
         }
      }
      return std::nullopt;
   }

   // ------------------------------------------------------------ replies

   // Replies are read by the supervisor's sign-in page and nobody else.
   std::vector<HttpHeader> cors(const HttpRequest& req)
   {
      auto headers = allowCors(req, supervisor);
      if (auto requested = req.getHeader("access-control-request-headers"))
         for (auto& h : headers)
            if (h.name == "Access-Control-Allow-Headers")
               h.value = std::string{*requested};
      headers.push_back({"Cache-Control", "no-store"});
      return headers;
   }

   template <typename T>
   HttpReply json(const HttpRequest& req, const T& value, HttpStatus status = HttpStatus::ok)
   {
      HttpReply reply{.status = status, .contentType = "application/json", .headers = cors(req)};
      psio::to_ijson(value, reply.body);
      return reply;
   }

   struct ErrorBody
   {
      std::string error;
      PSIO_REFLECT(ErrorBody, attr(error, utf8))
   };

   HttpReply fail(const HttpRequest& req, HttpStatus status, std::string_view message)
   {
      return json(req, ErrorBody{std::string{message}}, status);
   }

   HttpReply failNoCors(HttpStatus status, std::string_view message)
   {
      HttpReply reply{.status = status, .contentType = "application/json"};
      psio::to_ijson(ErrorBody{std::string{message}}, reply.body);
      return reply;
   }

   HttpReply redirectTo(std::string location)
   {
      return HttpReply{.status  = HttpStatus::found,
                       .headers = {{"Location", std::move(location)}, {"Cache-Control", "no-store"}}};
   }

   // scheme://<service>.<root host>[:port]
   std::string siblingOrigin(const HttpRequest&          req,
                             std::optional<std::int32_t> socket,
                             AccountNumber               service)
   {
      std::string scheme = "https://";
      if (auto proto = forwardedProto(req))
         scheme = *proto + "://";
      else if (socket)
         scheme = to<XHttp>().isSecure(*socket) ? "https://" : "http://";
      std::string origin = scheme + service.str() + ".";
      origin += to<XHttp>().rootHost(req.host);
      origin += hostHeaderPortSuffix(req);
      return origin;
   }

   // The sign-in page's own query string, given back to it unchanged. It is
   // only ever appended to the supervisor's sign-in page URL.
   bool validResume(std::string_view resume)
   {
      return resume.size() <= 512 &&
             std::ranges::all_of(resume, [](unsigned char c) {
                return std::isalnum(c) || std::string_view{"-._~%=&/"}.find(c) !=
                                              std::string_view::npos;
             });
   }

   // -------------------------------------------------------------- links

   std::optional<SignupLink> linkOfGuest(std::string_view guest)
   {
      std::optional<SignupLink> result;
      PSIBASE_SUBJECTIVE_TX
      {
         result.reset();
         auto index = XSignup{}.open<SignupLinkTable>().getIndex<1>();
         for (auto row : index.subindex(std::string{guest}))
         {
            // Prefer the link that already has an account.
            if (!result || row.account)
               result = std::move(row);
         }
      }
      return result;
   }

   // The auth-sig record of `account`, if it is an auth-sig account. Asked
   // of auth-sig itself: its tables are not readable from here. Who the
   // account's keys and partner are does not depend on its state, so this
   // answers the same while the account is paused or frozen.
   std::optional<AuthSig::AuthRecord> recordOf(AccountNumber account)
   {
      auto row = to<Accounts>().getAccount(account);
      if (!row || row->authService != AuthSig::AuthSig::service)
         return std::nullopt;
      return to<AuthSig::AuthSig>().getRecord(account);
   }

   // Whether `account` is an auth-sig account whose owner key is `key`.
   bool hasOwnerKey(AccountNumber account, const std::vector<unsigned char>& key)
   {
      auto record = recordOf(account);
      return record && record->owner.key.data == key;
   }

   // Notices that an issued creation transaction has landed. The account is
   // this link's if it exists with the owner key the transaction was issued
   // for.
   SignupLink settle(SignupLink link)
   {
      if (link.account || !link.pending)
         return link;
      auto name    = *link.pending;
      auto account = to<Accounts>().getAccount(name);
      bool mine    = account && hasOwnerKey(name, link.pending_key);
      if (mine)
      {
         link.account = name;
         link.pending.reset();
         link.pending_key.clear();
      }
      else if (account || link.pending_until <= wallNow())
      {
         // Someone else took the name, or the transaction was never pushed.
         link.pending.reset();
         link.pending_key.clear();
      }
      else
      {
         return link;
      }
      PSIBASE_SUBJECTIVE_TX
      {
         XSignup{}.open<SignupLinkTable>().put(link);
      }
      return link;
   }

   // Every link of a guest, each settled
   std::vector<SignupLink> linksOfGuest(std::string_view guest)
   {
      std::vector<SignupLink> result;
      PSIBASE_SUBJECTIVE_TX
      {
         result.clear();
         auto index = XSignup{}.open<SignupLinkTable>().getIndex<1>();
         for (auto row : index.subindex(std::string{guest}))
            result.push_back(std::move(row));
      }
      for (auto& link : result)
         link = settle(std::move(link));
      return result;
   }

   // Links a provider identity to a guest. Returns an error message if the
   // identity has already been used to create an account for someone else.
   std::optional<std::string> linkGuest(std::string_view provider,
                                        std::string_view subject,
                                        std::string_view handle,
                                        std::string_view guest)
   {
      std::optional<std::string> error;
      PSIBASE_SUBJECTIVE_TX
      {
         error.reset();
         auto table    = XSignup{}.open<SignupLinkTable>();
         auto existing = table.get(std::tuple{std::string{provider}, std::string{subject}});
         if (existing && existing->guest != guest && (existing->account || existing->pending))
         {
            error = "This sign-in has already been used to create an account.";
         }
         else
         {
            SignupLink link = existing.value_or(SignupLink{.provider = std::string{provider},
                                                           .subject  = std::string{subject},
                                                           .created  = wallNow()});
            link.handle = std::string{handle};
            link.guest  = std::string{guest};
            table.put(link);
         }
      }
      return error;
   }

   // ------------------------------------------------------------ sponsor

   SubjectPublicKeyInfo sponsorKey()
   {
      std::optional<SponsorKeyRow> row;
      PSIBASE_SUBJECTIVE_TX
      {
         row = XSignup{}.open<SponsorKeyTable>().get({});
      }
      if (row)
         return row->key;
      auto key = to<XKeys>().newKey();
      PSIBASE_SUBJECTIVE_TX
      {
         auto table = XSignup{}.open<SponsorKeyTable>();
         // Another request may have created one in the meantime.
         if (auto existing = table.get({}))
            row = existing;
         else
            table.put(SponsorKeyRow{key});
      }
      if (row)
      {
         to<XKeys>().deleteKey(key);
         return row->key;
      }
      return key;
   }

   // Whether the sponsor account exists on chain with this node's key.
   bool sponsorReady(const SignupConfig& config)
   {
      std::optional<SponsorKeyRow> row;
      PSIBASE_SUBJECTIVE_TX
      {
         row = XSignup{}.open<SponsorKeyTable>().get({});
      }
      if (!row)
         return false;
      // The sponsor signs with the key x-keys holds for it: either of its keys.
      auto record = recordOf(config.sponsor);
      return record && (record->active.key.data == row->key.data ||
                        record->owner.key.data == row->key.data);
   }

   // ----------------------------------------------------- recovery grants

   std::optional<SignupRecoveryGrant> grantOf(std::string_view guest)
   {
      std::optional<SignupRecoveryGrant> result;
      PSIBASE_SUBJECTIVE_TX
      {
         auto table = XSignup{}.open<SignupRecoveryGrantTable>();
         result     = table.get(std::string{guest});
         if (result && result->expires <= wallNow())
         {
            table.remove(*result);
            result.reset();
         }
      }
      return result;
   }

   void putGrant(std::string_view guest, AccountNumber account)
   {
      PSIBASE_SUBJECTIVE_TX
      {
         XSignup{}.open<SignupRecoveryGrantTable>().put(SignupRecoveryGrant{
             .guest = std::string{guest}, .account = account, .expires = wallNow() + recoveryGrantTtl});
      }
   }

   struct RecoveryInfo
   {
      AccountNumber account;
      std::uint32_t valid_seconds = 0;
      PSIO_REFLECT(RecoveryInfo, account, valid_seconds)
   };

   RecoveryInfo describe(const SignupRecoveryGrant& grant)
   {
      auto left = std::chrono::duration_cast<std::chrono::seconds>(grant.expires - wallNow());
      return RecoveryInfo{grant.account,
                          static_cast<std::uint32_t>(std::max<std::int64_t>(left.count(), 0))};
   }

   // Whether the provider identity (provider, subject) is the one `account`
   // was created with. The development provider checks nothing when it
   // links, and checks nothing here: any account created through it.
   bool createdWith(std::string_view provider, std::string_view subject, AccountNumber account)
   {
      std::vector<SignupLink> candidates;
      PSIBASE_SUBJECTIVE_TX
      {
         candidates.clear();
         auto table = XSignup{}.open<SignupLinkTable>();
         if (provider == devProvider)
         {
            for (auto row : table.getIndex<2>().subindex(account))
               if (row.provider == devProvider)
                  candidates.push_back(std::move(row));
         }
         else if (auto link = table.get(std::tuple{std::string{provider}, std::string{subject}}))
            candidates.push_back(std::move(*link));
      }
      // A creation that has landed but was not looked at since is the link's account too.
      for (auto& link : candidates)
         if (settle(std::move(link)).account == account)
            return true;
      return false;
   }

   // ----------------------------------------------------------- outbound

   std::int32_t sendTo(std::string_view url, HttpRequest request)
   {
      auto split     = splitURL(url);
      request.host   = std::string{split.host};
      request.target = split.path.empty() ? "/" : std::string{split.path};
      std::optional<TLSInfo> tls;
      if (split.scheme == "https")
         tls.emplace();
      return to<XHttp>().sendRequest(std::move(request), tls, std::nullopt);
   }

   void track(std::int32_t outbound, MethodNumber callback, SignupPendingRequest pending)
   {
      pending.socket = outbound;
      PSIBASE_SUBJECTIVE_TX
      {
         to<XHttp>().setCallback(outbound, callback, MethodNumber{"onError"});
         XSignup{}.open<SignupPendingRequestTable>().put(pending);
      }
   }

   SignupPendingRequest takePending(std::int32_t socket)
   {
      std::optional<SignupPendingRequest> pending;
      PSIBASE_SUBJECTIVE_TX
      {
         auto table = XSignup{}.open<SignupPendingRequestTable>();
         pending    = table.get(socket);
         check(pending.has_value(), "no pending request on socket " + std::to_string(socket));
         table.remove(*pending);
      }
      return *pending;
   }

   // Sends the waiting browser its answer. The browser's request came from
   // the sign-in page, so the reply names that origin.
   void replyToBrowser(const SignupPendingRequest& pending, HttpReply reply)
   {
      reply.headers.push_back({"Access-Control-Allow-Origin", pending.origin});
      reply.headers.push_back({"Cache-Control", "no-store"});
      PSIBASE_SUBJECTIVE_TX
      {
         to<XHttp>().autoClose(pending.client, true);
         to<XHttp>().sendReply(pending.client, reply);
      }
   }

   // Reads a dot-separated path out of a provider's JSON as text.
   std::optional<std::string> jsonText(const psio::json_value& root, std::string_view path)
   {
      const psio::json_value* value = &root;
      while (!path.empty())
      {
         auto key = path.substr(0, path.find('.'));
         path.remove_prefix(std::min(path.size(), key.size() + 1));
         value = value->find(key);
         if (!value)
            return std::nullopt;
      }
      if (auto text = value->as_string())
         return *text;
      if (auto number = value->as_number())
         return number->text;
      return std::nullopt;
   }

   std::optional<psio::json_value> parseJson(const HttpReply& reply)
   {
      if (reply.status != HttpStatus::ok)
         return std::nullopt;
      return psio::from_ijson<psio::json_value>(std::string(reply.body.begin(), reply.body.end()));
   }

   // -------------------------------------------------------------- status

   struct ProviderInfo
   {
      std::string name;
      std::string label;
      PSIO_REFLECT(ProviderInfo, attr(name, utf8), attr(label, utf8))
   };

   struct LinkInfo
   {
      std::string                  provider;
      std::string                  handle;
      std::optional<AccountNumber> account;
      std::optional<AccountNumber> pending;
      PSIO_REFLECT(LinkInfo, attr(provider, utf8), attr(handle, utf8), account, pending)
   };

   struct Status
   {
      bool                      open = false;
      std::vector<ProviderInfo> providers;
      std::string               guest;
      std::optional<LinkInfo>   link;
      // The accounts created with this guest's provider identities
      std::vector<AccountNumber> accounts;
      // The recovery grant this guest holds, if any
      std::optional<RecoveryInfo> recovery;
      // The account that creates accounts here and so is their default
      // recovery partner. Public: it is in every such account's record.
      AccountNumber sponsor;
      PSIO_REFLECT(Status, open, providers, attr(guest, utf8), link, accounts, recovery, sponsor)
   };

   LinkInfo describe(const SignupLink& link)
   {
      return LinkInfo{link.provider, link.handle, link.account, link.pending};
   }

   HttpReply serveStatus(const HttpRequest& req, const SessionInfo& session)
   {
      auto   config = readConfig();
      Status status{.open = config.open && sponsorReady(config), .guest = session.guest};
      status.sponsor = config.sponsor;
      for (const auto& p : config.providers)
      {
         auto full = withDefaults(p);
         if (usable(full))
            status.providers.push_back({full.name, *full.label});
      }
      if (config.dev_provider)
         status.providers.push_back({devProvider, devProviderLabel});
      if (!session.guest.empty())
      {
         for (auto& link : linksOfGuest(session.guest))
         {
            if (link.account)
               status.accounts.push_back(*link.account);
            // Prefer the link that already has an account.
            if (!status.link || link.account)
               status.link = describe(link);
         }
         if (auto grant = grantOf(session.guest))
            status.recovery = describe(*grant);
      }
      return json(req, status);
   }

   // --------------------------------------------------------------- oauth

   struct RecoveryReply
   {
      RecoveryInfo recovery;
      PSIO_REFLECT(RecoveryReply, recovery)
   };

   constexpr auto notCreatedWith =
       "That account was not created with this sign-in.";

   struct StartRequest
   {
      std::string provider;
      std::string browser;
      std::string resume;
      // "signup" (the default) or "recover", which needs `account`
      std::optional<std::string>   purpose;
      std::optional<AccountNumber> account;
      PSIO_REFLECT(StartRequest,
                   attr(provider, utf8),
                   attr(browser, utf8),
                   attr(resume, utf8),
                   attr(purpose, utf8),
                   account)
   };

   struct StartReply
   {
      // Where to send the browser; empty when the link is already made.
      std::string             url;
      std::optional<LinkInfo> link;
      // Set when a recovery was granted without leaving the page
      std::optional<RecoveryInfo> recovery;
      PSIO_REFLECT(StartReply, attr(url, utf8), link, recovery)
   };

   // Records a provider round trip that is about to start, and returns the
   // provider's page to send the browser to.
   std::string beginRoundTrip(const SignupProvider& provider, const SignupAuthRequest& started)
   {
      auto now = wallNow();
      PSIBASE_SUBJECTIVE_TX
      {
         auto                           table = XSignup{}.open<SignupAuthRequestTable>();
         std::vector<SignupAuthRequest> expired;
         for (auto row : table.getIndex<1>())
         {
            if (row.expires > now)
               break;
            expired.push_back(std::move(row));
         }
         for (const auto& row : expired)
            table.remove(row);
         table.put(started);
      }
      auto query = formEncode({{"response_type", "code"},
                               {"client_id", *provider.client_id},
                               {"redirect_uri", started.redirect_uri},
                               {"scope", *provider.scope},
                               {"state", started.state},
                               {"code_challenge", codeChallenge(started.code_verifier)},
                               {"code_challenge_method", "S256"}});
      return *provider.authorize_url + "?" + query;
   }

   // Asks the provider for the token its authorization code stands for, and
   // returns the socket of that request.
   std::int32_t requestToken(const SignupProvider& provider, const SignupAuthRequest& started)
   {
      std::string             form;
      std::vector<HttpHeader> headers{{"Accept", "application/json"},
                                      {"User-Agent", "psibase-node"}};
      if (*provider.token_auth == "basic")
      {
         form = formEncode({{"grant_type", "authorization_code"},
                            {"code", *started.code},
                            {"redirect_uri", started.redirect_uri},
                            {"code_verifier", started.code_verifier}});
         auto credentials = *provider.client_id + ":" + *provider.client_secret;
         headers.push_back({"Authorization", "Basic " + toBase64(credentials)});
      }
      else
      {
         form = formEncode({{"grant_type", "authorization_code"},
                            {"client_id", *provider.client_id},
                            {"client_secret", *provider.client_secret},
                            {"code", *started.code},
                            {"redirect_uri", started.redirect_uri},
                            {"code_verifier", started.code_verifier}});
      }
      // x-http does not add Content-Length to outgoing requests
      headers.push_back({"Content-Length", std::to_string(form.size())});
      return sendTo(*provider.token_url,
                    HttpRequest{.method      = "POST",
                                .contentType = "application/x-www-form-urlencoded",
                                .headers     = std::move(headers),
                                .body        = std::vector<char>(form.begin(), form.end())});
   }

   HttpReply serveStart(const HttpRequest&          req,
                        std::optional<std::int32_t> socket,
                        const SessionInfo&          session)
   {
      auto body   = psio::from_ijson<StartRequest>(req.body);
      auto config = readConfig();
      // A sign-in is for signing up, or for proving ownership of an account
      // so that the sponsor acts as its recovery partner.
      std::optional<AccountNumber> recover;
      if (body.purpose && *body.purpose == "recover")
      {
         if (!body.account || *body.account == AccountNumber{})
            return fail(req, HttpStatus::badRequest, "Which account?");
         recover = body.account;
      }
      else if (body.purpose && *body.purpose != "signup")
         return fail(req, HttpStatus::badRequest, "Unknown purpose.");
      // A node that has stopped creating accounts still stands by the ones it created.
      if (!config.open && !recover)
         return fail(req, HttpStatus::serviceUnavailable, "This node is not creating accounts.");

      if (body.provider == devProvider)
      {
         if (!config.dev_provider)
            return fail(req, HttpStatus::notFound, "Unknown sign-in provider.");
         if (recover)
         {
            if (!createdWith(devProvider, session.guest, *recover))
               return fail(req, HttpStatus::forbidden, notCreatedWith);
            putGrant(session.guest, *recover);
            return json(req, StartReply{.recovery = describe(*grantOf(session.guest))});
         }
         if (auto error = linkGuest(devProvider, session.guest, "developer", session.guest))
            return fail(req, HttpStatus::conflict, *error);
         return json(req, StartReply{.link = describe(*linkOfGuest(session.guest))});
      }

      auto provider = findProvider(config, body.provider);
      if (!provider)
         return fail(req, HttpStatus::notFound, "Unknown sign-in provider.");
      if (body.browser.size() != 64 || !validResume(body.resume))
         return fail(req, HttpStatus::badRequest, "Malformed request.");

      auto              now = wallNow();
      SignupAuthRequest started{
          .state         = randomToken(),
          .guest         = session.guest,
          .provider      = provider->name,
          .code_verifier = randomToken(),
          .redirect_uri  = siblingOrigin(req, socket, XSignup::service) + "/oauth/callback",
          .browser       = body.browser,
          .resume        = body.resume,
          .expires       = now + authRequestTtl,
          .recover       = recover};
      return json(req, StartReply{.url = beginRoundTrip(*provider, started)});
   }

   struct CallbackQuery
   {
      std::string code;
      std::string state;
      std::string error;
      PSIO_REFLECT(CallbackQuery, attr(code, utf8), attr(state, utf8), attr(error, utf8))
   };

   // The way back from the provider for a round trip that /begin started
   // (see the tickets below)
   std::optional<HttpReply> ticketCallback(std::int32_t       socket,
                                           SignupAuthRequest  started,
                                           const std::string& code);
   // Its answer to a browser that is not the one that began
   HttpReply otherBrowser(const SignupAuthRequest& started, std::string_view problem);
   HttpReply seeOther(std::string location);

   // The cookie that ties a round trip /begin started to the browser that
   // began it. Its name comes from the state, so that sign-ups begun in two
   // tabs each keep their own; a browser holds no more of them than it
   // began in the ten minutes one lives.
   std::string beginCookieName(std::string_view state)
   {
      return "__Host-SIGNUP-" + sha256Hex(state).substr(0, 8);
   }

   // Whether two hashes (hex) are the same, in time that does not depend on
   // where they differ.
   bool sameHash(std::string_view a, std::string_view b)
   {
      if (a.size() != b.size())
         return false;
      unsigned char differ = 0;
      for (std::size_t i = 0; i < a.size(); ++i)
         differ |= static_cast<unsigned char>(a[i] ^ b[i]);
      return differ == 0;
   }

   // The cookie that ties a ticket to the browser it was issued to
   // (gofractally/psibase#2390). The ticket is in addresses, and so can be
   // handed to another person; the secret in this cookie cannot. Its name
   // comes from the ticket, so that sign-ups in two tabs each keep their
   // own.
   std::string ticketCookieName(std::string_view ticket)
   {
      return "__Host-SIGNUP-T-" + sha256Hex(ticket).substr(0, 8);
   }

   // Sets the cookie of `row`'s browser for as long as the ticket lives
   // from now (and so clears it for a ticket that has expired).
   // Lax, not Strict: the name page is reached by a navigation from the
   // provider's site, and again from the vault's.
   HttpHeader ticketCookie(const SignupTicket& row, std::string_view secret)
   {
      auto left = std::chrono::duration_cast<std::chrono::seconds>(
                      row.expires - wallNow() + std::chrono::microseconds(999999))
                      .count();
      return {"Set-Cookie", ticketCookieName(row.ticket) + "=" + std::string{secret} +
                                "; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=" +
                                std::to_string(std::max<std::int64_t>(left, 0))};
   }

   // The secret of `row`'s cookie as this request shows it, if the request
   // comes from the browser the ticket was issued to. A ticket with no
   // browser has no holder.
   std::optional<std::string> holderSecret(const HttpRequest& req, const SignupTicket& row)
   {
      std::string shown;
      for (auto value : req.getCookie(ticketCookieName(row.ticket)))
         shown = std::string{value};
      if (row.browser.empty() || !sameHash(sha256Hex(shown), row.browser))
         return std::nullopt;
      return shown;
   }

   constexpr auto otherBrowserText = "This sign-up was started in another browser. Start again.";

   // The provider sends the browser here. For a round trip of the sign-in
   // page nothing is trusted yet: the code is parked, and the sign-in page,
   // holding the secret, must claim it. For one that /begin started there
   // is no page in between: the code is used now, for that ticket.
   std::optional<HttpReply> serveCallback(const HttpRequest&          req,
                                          std::optional<std::int32_t> socket)
   {
      auto                             query = req.query<CallbackQuery>();
      std::optional<SignupAuthRequest> started;
      bool                             ofTicket = false;
      bool                             sameBrowser = false;
      bool                             used        = false;
      bool                             unknown     = false;
      // What this browser shows of the secret /begin gave the one that began
      std::string shown;
      for (auto value : req.getCookie(beginCookieName(query.state)))
         shown = sha256Hex(value);
      PSIBASE_SUBJECTIVE_TX
      {
         auto table  = XSignup{}.open<SignupAuthRequestTable>();
         started     = table.get(query.state);
         ofTicket    = started && started->ticket;
         sameBrowser = ofTicket && sameHash(shown, started->browser);
         used        = sameBrowser && started->code.has_value();
         unknown     = !started;
         // The browser that began gets one attempt: whatever happens next,
         // the round trip is over. The row is kept, marked as used, so that
         // coming here again is answered with the app to go back to. Any
         // other browser changes nothing: it cannot spend somebody else's
         // round trip.
         if (sameBrowser && !used)
         {
            auto spent = *started;
            spent.code = std::string{};
            table.put(spent);
         }
         else if (ofTicket)
            ;
         else if (started && !started->code && started->expires > wallNow())
         {
            if (query.code.empty())
               table.remove(*started);
            else
            {
               started->code = query.code;
               table.put(*started);
            }
         }
         else
            started.reset();
      }
      // A state nobody was given, or one that has been used: the first
      // page, which says so. (A state the sign-in page's own flow was given
      // is answered below as it always was, used or not.)
      if (unknown)
         return seeOther("/?" + formEncode({{"provider_error", "unknown"}}));
      if (ofTicket && !sameBrowser)
         return otherBrowser(*started, "other-browser");
      if (used)
         return otherBrowser(*started, "unknown");
      if (ofTicket)
         return ticketCallback(*socket, std::move(*started), query.code);
      auto page = siblingOrigin(req, socket, supervisor) + signInPage;
      if (!started)
         return redirectTo(page + "?step=account&provider_error=expired");
      auto to = page + "?" + started->resume + (started->resume.empty() ? "" : "&") + "step=account";
      if (query.code.empty())
         return redirectTo(to + "&provider_error=cancelled");
      return redirectTo(to + "&state=" + started->state);
   }

   struct FinishRequest
   {
      std::string state;
      std::string secret;
      PSIO_REFLECT(FinishRequest, attr(state, utf8), attr(secret, utf8))
   };

   std::optional<HttpReply> serveFinish(const HttpRequest&          req,
                                        std::optional<std::int32_t> socket,
                                        const SessionInfo&          session)
   {
      auto                             body = psio::from_ijson<FinishRequest>(req.body);
      std::optional<SignupAuthRequest> started;
      PSIBASE_SUBJECTIVE_TX
      {
         auto table = XSignup{}.open<SignupAuthRequestTable>();
         started    = table.get(body.state);
         // One attempt: whatever happens next, the code is spent.
         if (started)
            table.remove(*started);
      }
      if (!started || !started->code || started->expires <= wallNow() ||
          started->guest != session.guest || sha256Hex(body.secret) != started->browser)
         return fail(req, HttpStatus::forbidden,
                     "This sign-in was not started from this browser, or it has expired.");

      auto provider = findProvider(readConfig(), started->provider);
      if (!provider)
         return fail(req, HttpStatus::serviceUnavailable, "Sign-in provider is not configured.");

      auto outbound = requestToken(*provider, *started);
      track(outbound, MethodNumber{"onToken"},
            SignupPendingRequest{.client   = *socket,
                                 .guest    = session.guest,
                                 .provider = provider->name,
                                 .origin   = std::string{req.getHeader("origin").value_or("")},
                                 .recover  = started->recover});
      PSIBASE_SUBJECTIVE_TX
      {
         to<XHttp>().autoClose(*socket, false);
      }
      return std::nullopt;
   }

   // -------------------------------------------------------------- create

   // A key as the page sends it
   struct KeyInput
   {
      std::vector<char> key;  // DER SubjectPublicKeyInfo
      std::uint64_t     seq = 0;
      PSIO_REFLECT(KeyInput, key, seq)

      // As auth-sig takes it, or nothing if no verifier accepts the key
      std::optional<AuthSig::KeySpec> spec() const
      {
         SubjectPublicKeyInfo spki{{key.begin(), key.end()}};
         if (!verifierFor(spki.data))
            return std::nullopt;
         return AuthSig::KeySpec{std::move(spki), seq, {}};
      }
   };

   struct CreateRequest
   {
      std::string name;
      KeyInput    owner;
      KeyInput    active;
      PSIO_REFLECT(CreateRequest, attr(name, utf8), owner, active)
   };

   struct CreateReply
   {
      // A packed SignedTransaction for the browser to push.
      std::vector<char> transaction;
      std::uint32_t     valid_seconds;
      PSIO_REFLECT(CreateReply, transaction, valid_seconds)
   };

   constexpr auto nameTaken = "That name is taken.";

   // Why text cannot be the name of a new account whoever has which
   // accounts, or nothing if it can.
   std::optional<std::string> nameShapeProblem(std::string_view text)
   {
      if (text.size() < minAccountNameLength)
         return "Names need at least " + std::to_string(minAccountNameLength) + " characters.";
      AccountNumber name{text};
      // Names are packed into 64 bits; long or unusual ones do not fit.
      if (name == AccountNumber{} || name.str() != text)
         return "That name doesn't fit. Try a shorter one, or fewer digits and hyphens.";
      if (text.ends_with('-') || text.starts_with("x-") || name.subaccount())
         return "That is not a valid account name.";
      return std::nullopt;
   }

   // Why a name cannot be used, or nothing if it can.
   std::optional<std::string> nameProblem(std::string_view text)
   {
      if (auto problem = nameShapeProblem(text))
         return problem;
      if (to<Accounts>().getAccount(AccountNumber{text}))
         return nameTaken;
      return std::nullopt;
   }

   struct NameQuery
   {
      std::string name;
      PSIO_REFLECT(NameQuery, attr(name, utf8))
   };

   struct NameReply
   {
      bool        ok = false;
      std::string problem;
      // Whether an account of this name exists, whatever its length: the
      // sign-in page asks for a name first and has to tell "sign in as it"
      // from "create it".
      bool taken = false;
      PSIO_REFLECT(NameReply, ok, attr(problem, utf8), taken)
   };

   HttpReply serveCheckName(const HttpRequest& req)
   {
      auto text    = req.query<NameQuery>().name;
      auto problem = nameProblem(text);
      AccountNumber name{text};
      bool taken = name != AccountNumber{} && name.str() == text &&
                   to<Accounts>().getAccount(name).has_value();
      return json(req, NameReply{!problem, problem.value_or(""), taken});
   }

   // A quantity of the network's token, in its smallest unit, as the chain
   // service below returns it
   struct GenesisQuantity
   {
      std::uint64_t value = 0;
      PSIO_REFLECT(GenesisQuantity, value)
   };

   // The chain service that funds new accounts, as much of it as is called here
   // (packages/user/Genesis).
   struct Genesis : psibase::Service
   {
      static constexpr auto service = AccountNumber{"genesis"};
      void            welcome(AccountNumber account);
      bool            is_sponsor(AccountNumber account);
      GenesisQuantity get_remaining();
      PSIO_REFLECT(Genesis,
                   method(welcome, account),
                   method(is_sponsor, account),
                   method(get_remaining))
   };

   // Whether the chain has that service and it lets this sponsor fund the
   // accounts it creates.
   bool fundsNewAccounts(AccountNumber sponsor)
   {
      return to<Accounts>().getAccount(Genesis::service).has_value() &&
             to<Genesis>().is_sponsor(sponsor);
   }

   // The actions of the transaction that creates `name` for `sponsor`.
   std::vector<Action> creationActions(AccountNumber           sponsor,
                                       AccountNumber           name,
                                       const AuthSig::KeySpec& owner,
                                       const AuthSig::KeySpec& active,
                                       bool                    funded)
   {
      Action create{.sender  = sponsor,
                    .service = AuthSig::AuthSig::service,
                    .method  = MethodNumber{"newAccount"},
                    // The sponsor, as the sender, becomes the account's
                    // recovery partner.
                    .rawData = psio::to_pssz(std::tuple{name, owner, active})};
      std::vector<Action> actions{std::move(create)};
      // On a network that funds its new accounts (gofractally/psibase#2331), the
      // sponsor has the account funded in the transaction that creates it: fuel,
      // so that it can act from the start, and PSI that WAITS for it, held by
      // the genesis service, until the account itself accepts PSI and claims it
      // (nothing is accepted for an account: gofractally/psibase#2404). If the
      // funds for new accounts are used up, that action fails, and the account
      // is not created.
      if (funded)
         actions.push_back(Action{.sender  = sponsor,
                                  .service = Genesis::service,
                                  .method  = MethodNumber{"welcome"},
                                  .rawData = psio::to_pssz(std::tuple{name})});
      return actions;
   }

   HttpReply serveCreate(const HttpRequest& req, const SessionInfo& session)
   {
      auto body   = psio::from_ijson<CreateRequest>(req.body);
      auto config = readConfig();
      if (!config.open || !sponsorReady(config))
         return fail(req, HttpStatus::serviceUnavailable, "This node is not creating accounts.");

      // The account's keys are derived by the browser for this account; they
      // are not the guest's key, and only their public halves come here.
      auto owner  = body.owner.spec();
      auto active = body.active.spec();
      if (!owner || !active)
         return fail(req, HttpStatus::badRequest, "Unsupported public key.");

      auto found = linkOfGuest(session.guest);
      if (!found)
         return fail(req, HttpStatus::forbidden,
                     "Sign in with a provider before creating an account.");
      auto link = settle(std::move(*found));
      if (link.account)
         return fail(req, HttpStatus::conflict,
                     "You already have the account " + link.account->str() + ".");

      if (auto problem = nameProblem(body.name))
         return fail(req, HttpStatus::badRequest, *problem);
      AccountNumber name{body.name};
      if (link.pending && *link.pending != name)
         return fail(req, HttpStatus::conflict,
                     "Still finishing " + link.pending->str() + ". Try again in a moment.");
      // Hold the name before signing, so one sign-in cannot mint two.
      link.pending       = name;
      link.pending_key   = owner->key.data;
      link.pending_until = wallNow() + std::chrono::seconds(creationSeconds + 15);
      PSIBASE_SUBJECTIVE_TX
      {
         XSignup{}.open<SignupLinkTable>().put(link);
      }

      auto trx = to<XKeys>().signTxFor(
          creationActions(config.sponsor, name, *owner, *active, fundsNewAccounts(config.sponsor)),
          creationSeconds);
      return json(req, CreateReply{psio::to_pssz(trx), creationSeconds});
   }

   // ------------------------------------------------------------- tickets

   std::string newTicketId()
   {
      char bytes[32];
      raw::getRandom(bytes, sizeof(bytes));
      return toBase64Url(std::string_view{bytes, sizeof(bytes)});
   }

   // 32 bytes as base64url without padding
   bool validTicketId(std::string_view text)
   {
      return text.size() == 43 && std::ranges::all_of(text, [](unsigned char c) {
                return std::isalnum(c) || c == '-' || c == '_';
             });
   }

   // Makes the ticket of a new sign-up. With `link` the provider step is
   // already complete (the guest of the present flow, after /oauth/finish).
   // Without it the ticket is `started`: it is verified when `guest` gets a
   // link (see finaliseTicket), or when a later step sets its `provider` and
   // `subject`.
   // How many tickets are `started`. Call inside PSIBASE_SUBJECTIVE_TX,
   // with the change to the tickets it counts.
   void countStarted(int change)
   {
      auto table = XSignup{}.open<SignupTicketCountTable>();
      auto row   = table.get({}).value_or(SignupTicketCount{});
      if (change < 0 && row.started < static_cast<std::uint32_t>(-change))
         row.started = 0;
      else
         row.started += change;
      table.put(row);
   }

   // A ticket as it is made. It is issued to the browser that asked: `secret` goes to it in
   // a cookie with the answer (ticketCookie), and the row keeps its hash.
   struct IssuedTicket
   {
      SignupTicket row;
      std::string  secret;
   };

   IssuedTicket issueTicket(const std::optional<SignupLink>& link,
                            std::string_view                 guest,
                            std::string_view                 app  = {},
                            std::string_view                 path = {},
                            std::string                      id   = newTicketId())
   {
      auto         now    = wallNow();
      auto         secret = newTicketId();
      SignupTicket ticket{.ticket  = std::move(id),
                          .guest   = std::string{guest},
                          .expires = now + ticketTtl,
                          .app     = std::string{app},
                          .path    = std::string{path},
                          .browser = sha256Hex(secret)};
      if (link)
      {
         ticket.provider = link->provider;
         ticket.subject  = link->subject;
         ticket.state    = SignupTicket::verified;
      }
      PSIBASE_SUBJECTIVE_TX
      {
         auto table = XSignup{}.open<SignupTicketTable>();
         // An expired ticket is kept for a while, so that its holder is told
         // that it expired and not that it never was.
         std::vector<SignupTicket> gone;
         for (auto row : table.getIndex<1>())
         {
            if (row.expires + ticketTtl > now)
               break;
            gone.push_back(std::move(row));
         }
         for (const auto& row : gone)
         {
            if (row.state == SignupTicket::started)
               countStarted(-1);
            table.remove(row);
         }
         if (!guest.empty())
         {
            std::vector<SignupTicket> mine;
            for (auto row : table.getIndex<2>().subindex(std::string{guest}))
               mine.push_back(std::move(row));
            while (mine.size() >= maxTicketsPerGuest)
            {
               // The one that expires first, of those not awaiting a creation
               auto oldest = mine.end();
               for (auto pos = mine.begin(); pos != mine.end(); ++pos)
                  if (pos->state != SignupTicket::submitted &&
                      (oldest == mine.end() || pos->expires < oldest->expires))
                     oldest = pos;
               if (oldest == mine.end())
                  break;
               if (oldest->state == SignupTicket::started)
                  countStarted(-1);
               table.remove(*oldest);
               mine.erase(oldest);
            }
         }
         if (ticket.state == SignupTicket::started)
         {
            // As many unverified tickets as may be kept: this one takes the
            // place of the one that expires first.
            auto count = XSignup{}.open<SignupTicketCountTable>().get({}).value_or(
                SignupTicketCount{});
            std::optional<SignupTicket> oldest;
            if (count.started >= maxStartedTickets)
               for (auto row : table.getIndex<3>().subindex(SignupTicket::started))
               {
                  oldest = std::move(row);
                  break;
               }
            if (oldest)
               table.remove(*oldest);
            else
               countStarted(1);
         }
         table.put(ticket);
      }
      return IssuedTicket{std::move(ticket), std::move(secret)};
   }

   std::optional<SignupTicket> readTicket(std::string_view id)
   {
      std::optional<SignupTicket> result;
      PSIBASE_SUBJECTIVE_TX
      {
         result = XSignup{}.open<SignupTicketTable>().get(std::string{id});
      }
      return result;
   }

   // A step was taken with the ticket: it lives for another `ticketTtl`.
   void touchTicket(SignupTicket& row)
   {
      auto expires = wallNow() + ticketTtl;
      PSIBASE_SUBJECTIVE_TX
      {
         auto table = XSignup{}.open<SignupTicketTable>();
         if (auto current = table.get(row.ticket))
         {
            current->expires = expires;
            table.put(*current);
         }
      }
      row.expires = expires;
   }

   // Stores what was noticed about a submitted creation (that it landed, or
   // that it was given up), unless the ticket has moved on meanwhile.
   void storeOutcome(const SignupTicket& row)
   {
      PSIBASE_SUBJECTIVE_TX
      {
         auto table   = XSignup{}.open<SignupTicketTable>();
         auto current = table.get(row.ticket);
         if (current && current->state == SignupTicket::submitted &&
             current->deadline == row.deadline)
         {
            auto next    = row;
            next.expires = current->expires;
            table.put(next);
         }
      }
   }

   // The provider step of a ticket is complete: it belongs to `link`.
   void bindTicket(SignupTicket& row, const SignupLink& link)
   {
      row.provider = link.provider;
      row.subject  = link.subject;
      if (row.state == SignupTicket::started)
         row.state = SignupTicket::verified;
      PSIBASE_SUBJECTIVE_TX
      {
         auto table = XSignup{}.open<SignupTicketTable>();
         if (auto current = table.get(row.ticket); current && current->provider.empty())
         {
            current->provider = row.provider;
            current->subject  = row.subject;
            if (current->state == SignupTicket::started)
            {
               current->state = SignupTicket::verified;
               countStarted(-1);
            }
            table.put(*current);
         }
      }
   }

   // The lines of a finalise answer
   struct CreatedLine
   {
      bool          created = true;
      AccountNumber account;
      PSIO_REFLECT(CreatedLine, created, account)
   };
   struct ErrorLine
   {
      std::string error;
      std::string code;
      PSIO_REFLECT(ErrorLine, attr(error, utf8), attr(code, utf8))
   };
   struct StatusLine
   {
      std::string status;
      PSIO_REFLECT(StatusLine, attr(status, utf8))
   };

   template <typename T>
   std::vector<char> lineOf(const T& value)
   {
      std::vector<char> line;
      psio::to_ijson(value, line);
      line.push_back('\n');
      return line;
   }

   std::vector<char> errorLine(std::string_view code, std::string_view text)
   {
      return lineOf(ErrorLine{std::string{text}, std::string{code}});
   }

   constexpr auto notConfirmed = "The account is not confirmed yet. Ask again in a moment.";
   // The status line of a finalise answer: the vault's page shows it to the
   // visitor while the request waits.
   constexpr auto waitingText = "Waiting for the network to confirm";

   // An error line with the usual words for its code
   std::vector<char> errorLine(std::string_view code)
   {
      std::string_view text = notConfirmed;
      if (code == "ticket-unknown")
         text = "This sign-up is not known here. Start again.";
      else if (code == "ticket-expired")
         text = "This sign-up has expired. Start again.";
      else if (code == "other-browser")
         text = otherBrowserText;
      else if (code == "not-verified")
         text = "Sign in with a provider before creating an account.";
      else if (code == "closed")
         text = "This node is not creating accounts.";
      else if (code == "no-funds")
         text = "The funds for new accounts are used up.";
      else if (code == "name-taken")
         text = nameTaken;
      return errorLine(code, text);
   }

   // Where a ticket's sign-up stands
   struct Standing
   {
      enum Kind
      {
         created,  // the account exists; `line` says so
         pending,  // a creation was handed in and is awaited
         failed,   // the last attempt ended with the error in `line`
         idle,     // no account has been asked for
      };
      Kind              kind = idle;
      std::vector<char> line;
   };

   // Where `row`'s sign-up stands now. Notices that a submitted creation has
   // landed (the account exists with the owner key it was asked for with) or
   // that the wait for it is over, and stores that.
   Standing standingOf(SignupTicket& row)
   {
      if (row.state == SignupTicket::submitted)
      {
         if (row.name && hasOwnerKey(*row.name, row.owner_key))
         {
            row.state = SignupTicket::created;
            storeOutcome(row);
         }
         else if (row.deadline <= wallNow())
         {
            row.state = SignupTicket::failed;
            row.error = notConfirmed;
            row.code  = "not-confirmed";
            storeOutcome(row);
         }
         else
            return Standing{Standing::pending, {}};
      }
      if (row.state == SignupTicket::created && row.name)
         return Standing{Standing::created, lineOf(CreatedLine{true, *row.name})};
      if (row.state == SignupTicket::failed)
         return Standing{Standing::failed, errorLine(row.code, row.error)};
      return Standing{Standing::idle, {}};
   }

   struct FinaliseRequest
   {
      std::string                ticket;
      // The three come together, or not at all: without them the request
      // asks where the sign-up stands.
      std::optional<std::string> name;
      std::optional<KeyInput>    owner;
      std::optional<KeyInput>    active;
      PSIO_REFLECT(FinaliseRequest, attr(ticket, utf8), attr(name, utf8), owner, active)
   };

   // What a finalise request is answered with
   struct FinaliseOutcome
   {
      // The request waits for the account (see holdFinalise)
      bool hold = false;
      // This request handed a creation transaction to the node
      bool submitted = false;
      // The last line of the answer, when the request does not wait
      std::vector<char> line;
   };

   // An attempt that ended before anything was handed in. The error is
   // kept, so that asking again is answered with it.
   FinaliseOutcome refuse(SignupTicket& row, std::string_view code, std::string_view text)
   {
      if (row.state == SignupTicket::verified || row.state == SignupTicket::failed)
      {
         row.state = SignupTicket::failed;
         row.error = std::string{text};
         row.code  = std::string{code};
         PSIBASE_SUBJECTIVE_TX
         {
            auto table   = XSignup{}.open<SignupTicketTable>();
            auto current = table.get(row.ticket);
            if (current && (current->state == SignupTicket::verified ||
                            current->state == SignupTicket::failed))
            {
               current->state = SignupTicket::failed;
               current->error = row.error;
               current->code  = row.code;
               table.put(*current);
            }
         }
      }
      return FinaliseOutcome{.line = errorLine(code, text)};
   }

   // The work of POST /finalise, once the request is known to be the
   // vault's and well formed. `owner` and `active` are the keys of `body`
   // as auth-sig takes them, set when `body` has them. `req` is looked at
   // for the ticket's cookie only; `cookie` is set to what the answer does
   // with that cookie, when it does anything.
   FinaliseOutcome finaliseTicket(const HttpRequest&                     req,
                                  const FinaliseRequest&                 body,
                                  const std::optional<AuthSig::KeySpec>& owner,
                                  const std::optional<AuthSig::KeySpec>& active,
                                  std::optional<HttpHeader>&             cookie)
   {
      auto answer = [](std::vector<char> line) { return FinaliseOutcome{.line = std::move(line)}; };
      if (!validTicketId(body.ticket))
         return answer(errorLine("ticket-unknown"));
      // Before a chain there are no accounts and no sponsor.
      if (!chainIsBooted())
         return answer(errorLine("closed"));
      auto found = readTicket(body.ticket);
      if (!found)
         return answer(errorLine("ticket-unknown"));
      auto row = std::move(*found);
      // The ticket's text is not enough: it is taken from the browser it
      // was issued to. Any other changes nothing, and is told nothing of
      // the ticket.
      auto secret = holderSecret(req, row);
      if (!secret)
         return answer(errorLine("other-browser"));
      if (row.expires <= wallNow())
      {
         cookie = ticketCookie(row, {});
         return answer(errorLine("ticket-expired"));
      }
      touchTicket(row);
      cookie = ticketCookie(row, *secret);

      // A creation that is in progress or done is what this ticket has:
      // whatever name and keys this request brings, it is answered with
      // that one's state, and nothing more is signed.
      auto standing = standingOf(row);
      if (standing.kind == Standing::created)
         return answer(std::move(standing.line));
      if (standing.kind == Standing::pending)
         return FinaliseOutcome{.hold = true};

      // A ticket made before the provider step takes the link of the guest
      // session that made it, once that guest has one.
      if (row.provider.empty() && !row.guest.empty())
         if (auto link = linkOfGuest(row.guest))
            bindTicket(row, *link);

      if (!body.name || !owner || !active)
      {
         if (standing.kind == Standing::failed)
            return answer(std::move(standing.line));
         if (row.provider.empty())
            return answer(errorLine("not-verified"));
         return answer(
             errorLine("not-confirmed", "No account has been asked for with this ticket yet."));
      }

      auto config = readConfig();
      if (!config.open || !sponsorReady(config))
         return answer(errorLine("closed"));

      // The provider identity the ticket belongs to
      if (row.provider.empty())
         return answer(errorLine("not-verified"));
      std::optional<SignupLink> link;
      PSIBASE_SUBJECTIVE_TX
      {
         link = XSignup{}.open<SignupLinkTable>().get(std::tuple{row.provider, row.subject});
      }
      if (!link)
         return answer(errorLine("not-verified"));
      // One provider identity, one account: as /create.
      auto settled = settle(std::move(*link));
      if (settled.account)
         return answer(errorLine("not-verified",
                                 "This sign-in has already been used to create the account " +
                                     settled.account->str() + "."));

      if (auto problem = nameShapeProblem(*body.name))
         return refuse(row, "name-invalid", *problem);
      AccountNumber name{*body.name};
      if (to<Accounts>().getAccount(name))
         return refuse(row, "name-taken", nameTaken);
      if (settled.pending && *settled.pending != name)
         return answer(errorLine("not-confirmed", "Still finishing " + settled.pending->str() +
                                                      ". Try again in a moment."));
      bool funded = fundsNewAccounts(config.sponsor);
      if (funded && to<Genesis>().get_remaining().value < welcomeBalance)
         return refuse(row, "no-funds", "The funds for new accounts are used up.");

      // Hold the name for this ticket before signing, in one step with the
      // look at the ticket: of two requests that come together one signs,
      // and the other waits for what that one started.
      auto deadline = wallNow() + finaliseAwait;
      bool won      = false;
      PSIBASE_SUBJECTIVE_TX
      {
         won          = false;
         auto tickets = XSignup{}.open<SignupTicketTable>();
         auto links   = XSignup{}.open<SignupLinkTable>();
         auto current = tickets.get(row.ticket);
         auto held    = links.get(std::tuple{row.provider, row.subject});
         if (!current || current->state == SignupTicket::submitted ||
             current->state == SignupTicket::created || !held || held->account ||
             (held->pending && *held->pending != name))
            continue;
         held->pending       = name;
         held->pending_key   = owner->key.data;
         held->pending_until = deadline;
         links.put(*held);
         row.state     = SignupTicket::submitted;
         row.name      = name;
         row.owner_key = owner->key.data;
         row.deadline  = deadline;
         row.error.clear();
         row.code.clear();
         row.expires = current->expires;
         tickets.put(row);
         won = true;
      }
      if (!won)
         return finaliseTicket(req, FinaliseRequest{.ticket = body.ticket}, std::nullopt,
                               std::nullopt, cookie);

      auto trx = to<XKeys>().signTxFor(
          creationActions(config.sponsor, name, *owner, *active, funded), finaliseSeconds);
      // The node takes it from here, as it takes a pushed transaction.
      to<RTransact>().submit(trx);
      return FinaliseOutcome{.hold = true, .submitted = true};
   }

   // The origin of `service`'s pages if `req` names it as its Origin:
   // https, or http on a localhost name; the host `<service>.<root>`; the
   // port the request came on. Nothing for any other Origin, or none.
   std::optional<std::string> originOf(const HttpRequest& req, AccountNumber service)
   {
      auto header = req.getHeader("origin");
      if (!header)
         return std::nullopt;
      std::string_view origin = *header;
      std::string_view rest;
      bool             plain = false;
      if (origin.starts_with("https://"))
         rest = origin.substr(8);
      else if (origin.starts_with("http://"))
      {
         rest  = origin.substr(7);
         plain = true;
      }
      else
         return std::nullopt;
      auto root = to<XHttp>().rootHost(req.host);
      if (root.empty())
         return std::nullopt;
      auto host = service.str() + "." + root;
      if (plain && !host.ends_with(".localhost"))
         return std::nullopt;
      host += hostHeaderPortSuffix(req);
      if (rest != host)
         return std::nullopt;
      return std::string{origin};
   }

   std::optional<std::string> vaultOrigin(const HttpRequest& req)
   {
      return originOf(req, vault);
   }

   // The vault's page asks with credentials (the ticket's cookie), so the
   // answer names the vault's origin itself and allows them. `origin` is
   // always what vaultOrigin gave.
   std::vector<HttpHeader> finaliseHeaders(std::string_view origin)
   {
      return {{"Access-Control-Allow-Origin", std::string{origin}},
              {"Access-Control-Allow-Credentials", "true"},
              {"Cache-Control", "no-store"},
              {"Vary", "Origin"}};
   }

   HttpReply finaliseReply(std::string_view origin, std::vector<char> lines)
   {
      return HttpReply{.contentType = "application/x-ndjson",
                       .body        = std::move(lines),
                       .headers     = finaliseHeaders(origin)};
   }

   // Keeps the request on `socket` waiting for `ticket`'s account. Returns
   // false, and keeps nothing, when as many requests wait as may.
   //
   // What a waiting request costs is its row here and its socket. A client
   // that goes away costs no more than one that stays: its row is dropped
   // and its socket answered (to nobody) when its time is up, like any
   // other. The node's idle timeout (http-timeout) does not cut a waiting
   // request off: it applies to a connection with nothing in progress.
   bool holdFinalise(std::int32_t socket, const std::string& ticket, const std::string& origin)
   {
      bool held = false;
      auto now  = monotonicNow();
      PSIBASE_SUBJECTIVE_TX
      {
         held              = false;
         auto        table = XSignup{}.open<SignupFinaliseWaitTable>();
         std::size_t count = 0;
         for (auto row : table.getIndex<0>())
            if (++count >= maxHeldFinalise)
               break;
         if (count >= maxHeldFinalise)
            continue;
         table.put(SignupFinaliseWait{.client   = socket,
                                      .ticket   = ticket,
                                      .origin   = origin,
                                      .deadline = now + finaliseAwait});
         to<XHttp>().autoClose(socket, false);
         // The looks at the waiting requests are all arranged here, one
         // every `finalisePollInterval` until just after this request's
         // time is up: a timer's callback cannot set the next timer (x-timer
         // is not entered again while it runs one). The looks serve every
         // waiting request, so only those past the last one arranged are
         // added: at most 37 for a request (`finaliseAwait` in looks, and
         // one), and none for one that comes right after another.
         auto pollTable = XSignup{}.open<SignupFinalisePollTable>();
         auto poll      = pollTable.get({}).value_or(SignupFinalisePoll{});
         auto last      = now + finaliseAwait + finalisePollInterval;
         auto next      = std::max(poll.until, now) + finalisePollInterval;
         for (; next <= last; next += finalisePollInterval)
         {
            to<XTimer>().runAt(next, MethodNumber{"onPoll"});
            poll.until = next;
         }
         pollTable.put(poll);
         held = true;
      }
      return held;
   }

   // Answers a waiting request, if it still waits.
   void answerHeld(const SignupFinaliseWait& waiting, const std::vector<char>& last)
   {
      // The row goes first, in a step of its own: whatever happens to the
      // reply, the request is not looked at again.
      bool mine = false;
      PSIBASE_SUBJECTIVE_TX
      {
         mine       = false;
         auto table = XSignup{}.open<SignupFinaliseWaitTable>();
         if (auto row = table.get(waiting.client); row && row->ticket == waiting.ticket)
         {
            table.remove(*row);
            mine = true;
         }
      }
      if (!mine)
         return;
      // A request waits only for a creation that was handed in.
      auto lines = lineOf(StatusLine{waitingText});
      lines.insert(lines.end(), last.begin(), last.end());
      auto reply = finaliseReply(waiting.origin, std::move(lines));
      PSIBASE_SUBJECTIVE_TX
      {
         to<XHttp>().autoClose(waiting.client, true);
         to<XHttp>().sendReply(waiting.client, reply);
      }
   }

   // Looks at every waiting finalise request, and answers the ones whose
   // account exists, whose creation was given up, or whose time is up.
   void pollFinalise()
   {
      std::vector<SignupFinaliseWait> waiting;
      auto                            now = monotonicNow();
      // The looks were all arranged when the requests were taken
      // (holdFinalise), so one that fails does not end the looking.
      PSIBASE_SUBJECTIVE_TX
      {
         waiting.clear();
         for (auto row : XSignup{}.open<SignupFinaliseWaitTable>().getIndex<0>())
            waiting.push_back(std::move(row));
      }
      std::map<std::string, Standing> standings;
      for (const auto& request : waiting)
      {
         auto pos = standings.find(request.ticket);
         if (pos == standings.end())
         {
            Standing standing{Standing::failed, errorLine("ticket-unknown")};
            if (auto row = readTicket(request.ticket))
               standing = standingOf(*row);
            pos = standings.emplace(request.ticket, std::move(standing)).first;
         }
         const auto& standing = pos->second;
         if (standing.kind == Standing::created || standing.kind == Standing::failed)
            answerHeld(request, standing.line);
         else if (standing.kind == Standing::idle || request.deadline <= now)
            answerHeld(request, errorLine("not-confirmed"));
      }
   }

   struct TicketReply
   {
      std::string ticket;
      PSIO_REFLECT(TicketReply, attr(ticket, utf8))
   };

   // A reply to the supervisor's page that sets a cookie, or the preflight
   // of one: the page asks with credentials, which the reply must allow by
   // name. Only a reply that names the supervisor's origin already does.
   void allowCredentials(std::vector<HttpHeader>& headers)
   {
      if (HttpHeader::get(headers, "Access-Control-Allow-Origin"))
         headers.push_back({"Access-Control-Allow-Credentials", "true"});
   }

   // POST /ticket: a ticket for the calling guest's sign-up, issued to the
   // browser that asks.
   HttpReply serveTicket(const HttpRequest& req, const SessionInfo& session)
   {
      auto issued = issueTicket(linkOfGuest(session.guest), session.guest);
      auto reply  = json(req, TicketReply{issued.row.ticket});
      allowCredentials(reply.headers);
      reply.headers.push_back(ticketCookie(issued.row, issued.secret));
      return reply;
   }

   // POST /finalise, and its preflight
   std::optional<HttpReply> serveFinalise(const HttpRequest& req, std::int32_t socket)
   {
      auto origin = vaultOrigin(req);
      if (!origin)
         return failNoCors(HttpStatus::forbidden, "Only the vault's pages finalise a sign-up.");
      if (req.method == "OPTIONS")
         return HttpReply{.headers = {{"Access-Control-Allow-Origin", *origin},
                                      {"Access-Control-Allow-Credentials", "true"},
                                      {"Access-Control-Allow-Methods", "POST"},
                                      {"Access-Control-Allow-Headers", "content-type"},
                                      {"Vary", "Origin"}}};
      if (req.method != "POST")
      {
         auto reply    = HttpReply::methodNotAllowed(req);
         reply.headers = finaliseHeaders(*origin);
         return reply;
      }
      auto bad = [&](std::string_view message)
      {
         auto reply    = failNoCors(HttpStatus::badRequest, message);
         reply.headers = finaliseHeaders(*origin);
         return reply;
      };
      if (req.contentType != "application/json")
         return bad("Content-Type must be application/json");
      if (req.body.size() > maxFinaliseBody)
         return bad("That is too long to be a finalise request.");
      FinaliseRequest body;
      if (!psio::decode_json_checked(psio::ijson{}, std::span<const char>{req.body}, body).ok())
         return bad("Malformed request.");
      bool some = body.name || body.owner || body.active;
      bool all  = body.name && body.owner && body.active;
      if (some && !all)
         return bad("A name, an owner key and an active key come together.");
      std::optional<AuthSig::KeySpec> owner, active;
      if (all)
      {
         owner  = body.owner->spec();
         active = body.active->spec();
         if (!owner || !active)
            return bad("Unsupported public key.");
      }

      std::optional<HttpHeader> cookie;
      auto                      outcome = finaliseTicket(req, body, owner, active, cookie);
      std::vector<char>         lines;
      if (outcome.submitted)
         lines = lineOf(StatusLine{waitingText});
      if (outcome.hold)
      {
         if (holdFinalise(socket, body.ticket, *origin))
            return std::nullopt;
         outcome.line = errorLine("not-confirmed");
      }
      lines.insert(lines.end(), outcome.line.begin(), outcome.line.end());
      auto reply = finaliseReply(*origin, std::move(lines));
      if (cookie)
         reply.headers.push_back(std::move(*cookie));
      return reply;
   }

   // ------------------------------------------------------ the own pages

   // What the service's two pages may do: load this host's scripts and
   // styles and ask this host, and nothing else. They are framed by nobody
   // and post no forms. (`img-src data:` is for the pages' own empty icon,
   // `<link rel="icon" href="data:,">`, which keeps a browser from asking
   // for /favicon.ico: without it every load of either page logged a
   // policy violation. An image from a data: address loads nothing from
   // anywhere.)
   constexpr auto pagePolicy =
       "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src data:; "
       "form-action 'none'; frame-ancestors 'none'; base-uri 'none'";

   // The pages and what they load (ui/src, written into SignupPages.hpp by
   // the build). A reply of a local service goes to the browser as the
   // service wrote it: no list of allowed headers stands in between.
   std::optional<HttpReply> servePage(const HttpRequest& req, std::string_view target)
   {
      struct File
      {
         std::string_view path;
         std::string_view type;
         std::string_view text;
         bool             page;
      };
      static constexpr File files[] = {
          {"/", "text/html", SignupPages::index_html, true},
          {"/name", "text/html", SignupPages::name_html, true},
          {"/how.js", "text/javascript", SignupPages::how_js, false},
          {"/name.js", "text/javascript", SignupPages::name_js, false},
          {"/common.js", "text/javascript", SignupPages::common_js, false},
          {"/signup.css", "text/css", SignupPages::signup_css, false},
      };
      for (const auto& file : files)
      {
         if (target != file.path)
            continue;
         if (req.method != "GET")
            return HttpReply::methodNotAllowed(req);
         HttpReply reply{.contentType = std::string{file.type},
                         .body        = std::vector<char>(file.text.begin(), file.text.end()),
                         .headers     = {{"Cache-Control", "no-cache"},
                                         {"Referrer-Policy", "no-referrer"},
                                         {"X-Content-Type-Options", "nosniff"}}};
         if (file.page)
            reply.headers.push_back({"Content-Security-Policy", pagePolicy});
         return reply;
      }
      return std::nullopt;
   }

   // An answer to one of the pages' own requests: read by this host's pages
   // only (it names no other origin), and not kept.
   template <typename T>
   HttpReply ownJson(const T& value)
   {
      HttpReply reply{.contentType = "application/json"};
      reply.headers.push_back({"Cache-Control", "no-store"});
      psio::to_ijson(value, reply.body);
      return reply;
   }

   HttpReply ownError(HttpStatus status, std::string_view message)
   {
      auto reply = failNoCors(status, message);
      reply.headers.push_back({"Cache-Control", "no-store"});
      return reply;
   }

   // Whether the request is one of this host's own pages asking in JSON; if
   // not, the reply that says so.
   std::optional<HttpReply> notOwnRequest(const HttpRequest& req)
   {
      if (!originOf(req, XSignup::service))
         return ownError(HttpStatus::forbidden, "Only this host's own pages ask this.");
      if (req.method != "POST")
         return HttpReply::methodNotAllowed(req);
      if (req.contentType != "application/json")
         return ownError(HttpStatus::unsupportedMediaType, "Content-Type must be application/json");
      if (req.body.size() > maxBeginBody)
         return ownError(HttpStatus::contentTooLarge, "That is too long.");
      return std::nullopt;
   }

   // The name of an app: an account name, written the one way it is written.
   bool validApp(std::string_view text)
   {
      if (text.empty() || text.size() > 18 || text[0] < 'a' || text[0] > 'z' ||
          !std::ranges::all_of(text, [](char c) {
             return (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '-';
          }))
         return false;
      AccountNumber name{text};
      return name != AccountNumber{} && name.str() == text;
   }

   // A path on the app's host and nowhere else: the rule of the entering
   // page (isLocalPath in packages/user/CommonApi/src/CommonApi.cpp).
   bool isLocalPath(std::string_view path)
   {
      return !path.empty() && path.size() <= 2048 && path[0] == '/' &&
             !path.starts_with("//") && path.find('\\') == std::string_view::npos &&
             std::ranges::none_of(path, [](unsigned char c) { return c < 0x20 || c == 0x7f; });
   }

   HttpReply seeOther(std::string location)
   {
      return HttpReply{.status  = HttpStatus::seeOther,
                       .headers = {{"Location", std::move(location)},
                                   {"Cache-Control", "no-store"},
                                   {"Referrer-Policy", "no-referrer"}}};
   }

   // The name page of a ticket whose provider step is complete
   HttpReply toName(std::string_view ticket)
   {
      return seeOther("/name?ticket=" + std::string{ticket});
   }

   // Back to the first page, which says what went wrong: `cancelled`,
   // `timeout` or `has-account`.
   HttpReply toHow(const std::optional<SignupTicket>& ticket, std::string_view problem)
   {
      if (!ticket)
         return seeOther("/?" + formEncode({{"provider_error", problem}}));
      return seeOther("/?" + formEncode({{"app", ticket->app},
                                         {"path", ticket->path},
                                         {"provider_error", problem}}));
   }

   // The same, at the end of a round trip: the cookie that tied it to this
   // browser has done its work.
   HttpReply endRoundTrip(HttpReply reply, std::string_view cookie)
   {
      reply.headers.push_back(
          {"Set-Cookie",
           std::string{cookie} + "=; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=0"});
      return reply;
   }

   // Back to the first page for a round trip that this request does not
   // take further: `other-browser`, or `unknown` for a state that was used.
   HttpReply otherBrowser(const SignupAuthRequest& started, std::string_view problem)
   {
      auto ticket = readTicket(*started.ticket);
      if (ticket && ticket->expires <= wallNow())
         ticket.reset();
      return toHow(ticket, problem);
   }

   // Gives a provider identity to a sign-up that has no guest session: the
   // link is made, or kept as it is with the handle of today. Nothing if
   // the identity has an account already.
   std::optional<SignupLink> linkTicket(std::string_view provider,
                                        std::string_view subject,
                                        std::string_view handle)
   {
      std::optional<SignupLink> existing;
      PSIBASE_SUBJECTIVE_TX
      {
         existing = XSignup{}.open<SignupLinkTable>().get(
             std::tuple{std::string{provider}, std::string{subject}});
      }
      if (existing && settle(std::move(*existing)).account)
         return std::nullopt;
      SignupLink link;
      PSIBASE_SUBJECTIVE_TX
      {
         auto table = XSignup{}.open<SignupLinkTable>();
         link       = table.get(std::tuple{std::string{provider}, std::string{subject}})
                    .value_or(SignupLink{.provider = std::string{provider},
                                         .subject  = std::string{subject},
                                         .created  = wallNow()});
         link.handle = std::string{handle};
         table.put(link);
      }
      return link;
   }

   // What a provider is called on the pages: as /status names it.
   std::string providerLabel(const SignupConfig& config, std::string_view name)
   {
      if (name == devProvider)
         return devProviderLabel;
      for (const auto& p : config.providers)
         if (p.name == name)
            return *withDefaults(p).label;
      return std::string{name};
   }

   struct BeginRequest
   {
      std::string provider;
      std::string app;
      std::string path;
      PSIO_REFLECT(BeginRequest, attr(provider, utf8), attr(app, utf8), attr(path, utf8))
   };

   struct BeginReply
   {
      std::string ticket;
      // The provider's page, or nothing for a provider that has none
      std::optional<std::string> url;
      PSIO_REFLECT(BeginReply, attr(ticket, utf8), attr(url, utf8))
   };

   // POST /begin: the first request of a sign-up, from the first page. It
   // needs no session. The ticket it makes is issued to this browser: the
   // answer sets the ticket's cookie, and the ticket counts only with it.
   HttpReply serveBegin(const HttpRequest& req, std::optional<std::int32_t> socket)
   {
      if (auto refused = notOwnRequest(req))
         return std::move(*refused);
      BeginRequest body;
      if (!psio::decode_json_checked(psio::ijson{}, std::span<const char>{req.body}, body).ok())
         return ownError(HttpStatus::badRequest, "Malformed request.");
      if (!validApp(body.app))
         return ownError(HttpStatus::badRequest, "That is not the name of an app.");
      if (!isLocalPath(body.path))
         return ownError(HttpStatus::badRequest, "That is not a page of the app.");
      auto config = readConfig();
      if (!chainIsBooted() || !config.open)
         return ownError(HttpStatus::forbidden, "This node is not creating accounts.");

      if (body.provider == devProvider)
      {
         if (!config.dev_provider)
            return ownError(HttpStatus::notFound, "Unknown sign-in provider.");
         // The development provider checks nothing, and answers at once.
         // Each sign-up through it is an identity of its own.
         auto id   = newTicketId();
         auto link = linkTicket(devProvider, id, "developer");
         check(link.has_value(), "a new ticket has no account");
         auto issued = issueTicket(link, {}, body.app, body.path, id);
         auto reply  = ownJson(BeginReply{issued.row.ticket, std::nullopt});
         reply.headers.push_back(ticketCookie(issued.row, issued.secret));
         return reply;
      }

      auto provider = findProvider(config, body.provider);
      if (!provider)
         return ownError(HttpStatus::notFound, "Unknown sign-in provider.");
      auto  issued = issueTicket(std::nullopt, {}, body.app, body.path);
      auto& ticket = issued.row;
      // The provider's answer is taken only from the browser that began
      // here: it is given a secret in a cookie, and the round trip keeps
      // the secret's hash. Without that, somebody could sign in at the
      // provider as themselves and have another person open the way back,
      // whose account would then be tied to the first one's identity.
      auto              secret = newTicketId();
      SignupAuthRequest started{
          .state         = randomToken(),
          .provider      = provider->name,
          .code_verifier = randomToken(),
          .redirect_uri  = siblingOrigin(req, socket, XSignup::service) + "/oauth/callback",
          .browser       = sha256Hex(secret),
          .expires       = wallNow() + authRequestTtl,
          .ticket        = ticket.ticket};
      auto reply = ownJson(BeginReply{ticket.ticket, beginRoundTrip(*provider, started)});
      // Lax, not Strict: the way back is a navigation from the provider's site.
      reply.headers.push_back(
          {"Set-Cookie",
           beginCookieName(started.state) + "=" + secret +
               "; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=" +
               std::to_string(std::chrono::duration_cast<std::chrono::seconds>(authRequestTtl)
                                  .count())});
      reply.headers.push_back(ticketCookie(ticket, issued.secret));
      return reply;
   }

   std::optional<HttpReply> ticketCallback(std::int32_t       socket,
                                           SignupAuthRequest  started,
                                           const std::string& code)
   {
      auto ticket = readTicket(*started.ticket);
      if (ticket && ticket->expires <= wallNow())
         ticket.reset();
      auto cookie = beginCookieName(started.state);
      if (!ticket)
         return endRoundTrip(toHow(ticket, "timeout"), cookie);
      if (code.empty())
         return endRoundTrip(toHow(ticket, "cancelled"), cookie);
      auto provider = findProvider(readConfig(), started.provider);
      if (started.expires <= wallNow() || !provider)
         return endRoundTrip(toHow(ticket, "timeout"), cookie);
      // The browser waits here while the provider is asked who this is.
      started.code  = code;
      auto outbound = requestToken(*provider, started);
      auto deadline = monotonicNow() + providerWait;
      track(outbound, MethodNumber{"onToken"},
            SignupPendingRequest{.client   = socket,
                                 .provider = provider->name,
                                 .ticket   = started.ticket,
                                 .deadline = deadline,
                                 .cookie   = cookie});
      PSIBASE_SUBJECTIVE_TX
      {
         to<XHttp>().autoClose(socket, false);
         to<XTimer>().runAt(deadline, MethodNumber{"onLate"});
      }
      return std::nullopt;
   }

   // Sends the browser that waits in /oauth/callback where it goes next.
   void redirectBrowser(const SignupPendingRequest& pending, HttpReply reply)
   {
      reply = endRoundTrip(std::move(reply), pending.cookie);
      PSIBASE_SUBJECTIVE_TX
      {
         to<XHttp>().autoClose(pending.client, true);
         to<XHttp>().sendReply(pending.client, reply);
      }
   }

   // The provider did not say who the visitor is: a round trip of a ticket
   // goes back to the first page.
   void ticketFailed(const SignupPendingRequest& pending)
   {
      auto ticket = readTicket(*pending.ticket);
      redirectBrowser(pending, toHow(ticket, "timeout"));
   }

   // The provider said who the visitor is: the ticket is that identity's,
   // unless it has an account already.
   void ticketVerified(const SignupPendingRequest& pending,
                       std::string_view            subject,
                       std::string_view            handle)
   {
      auto ticket = readTicket(*pending.ticket);
      if (ticket && ticket->expires <= wallNow())
         ticket.reset();
      if (!ticket)
         return redirectBrowser(pending, toHow(ticket, "timeout"));
      auto link = linkTicket(pending.provider, subject, handle);
      if (!link)
         return redirectBrowser(pending, toHow(ticket, "has-account"));
      bindTicket(*ticket, *link);
      touchTicket(*ticket);
      redirectBrowser(pending, toName(ticket->ticket));
   }

   struct TicketInfoRequest
   {
      std::string ticket;
      PSIO_REFLECT(TicketInfoRequest, attr(ticket, utf8))
   };

   struct TicketInfo
   {
      // "started", "verified" or "created"
      std::string state;
      // Who the provider said the visitor is, and what the provider is called
      std::string handle;
      std::string provider;
      std::string app;
      std::string path;
      // When created
      std::optional<AccountNumber> account;
      PSIO_REFLECT(TicketInfo,
                   attr(state, utf8),
                   attr(handle, utf8),
                   attr(provider, utf8),
                   attr(app, utf8),
                   attr(path, utf8),
                   account)
   };

   // POST /ticket/info: where a sign-up stands, for the name page. It says
   // what the ticket's holder gave or was told, and nothing else.
   HttpReply serveTicketInfo(const HttpRequest& req)
   {
      if (auto refused = notOwnRequest(req))
         return std::move(*refused);
      TicketInfoRequest body;
      if (!psio::decode_json_checked(psio::ijson{}, std::span<const char>{req.body}, body).ok())
         return ownError(HttpStatus::badRequest, "Malformed request.");
      std::optional<SignupTicket> row;
      if (validTicketId(body.ticket))
         row = readTicket(body.ticket);
      if (!row)
         return ownError(HttpStatus::notFound, "This sign-up is not known here.");
      // Only the browser the ticket was issued to is told anything of it.
      auto secret = holderSecret(req, *row);
      if (!secret)
      {
         auto reply   = ownJson(ErrorLine{otherBrowserText, "other-browser"});
         reply.status = HttpStatus::forbidden;
         return reply;
      }
      if (row->expires <= wallNow())
      {
         auto reply = ownError(HttpStatus::gone, "This sign-up has expired.");
         reply.headers.push_back(ticketCookie(*row, {}));
         return reply;
      }
      touchTicket(*row);

      TicketInfo info{.state = "started", .app = row->app, .path = row->path};
      // A creation that has landed since is noticed here.
      if (chainIsBooted())
         standingOf(*row);
      if (row->state == SignupTicket::created)
      {
         info.state   = "created";
         info.account = row->name;
      }
      else if (row->state != SignupTicket::started)
         info.state = "verified";
      if (!row->provider.empty())
      {
         info.provider = providerLabel(readConfig(), row->provider);
         std::optional<SignupLink> link;
         PSIBASE_SUBJECTIVE_TX
         {
            link = XSignup{}.open<SignupLinkTable>().get(std::tuple{row->provider, row->subject});
         }
         if (link)
            info.handle = link->handle;
      }
      auto reply = ownJson(info);
      reply.headers.push_back(ticketCookie(*row, *secret));
      return reply;
   }

   // GET /name: the name page. With a ticket that is known it is the page
   // only in the browser the ticket was issued to; any other is sent to the
   // first page, as a browser that did not begin is on the way back from
   // the provider. (A ticket that is not known is the page's to explain.)
   std::optional<HttpReply> serveNamePage(const HttpRequest& req)
   {
      auto page = servePage(req, "/name");
      if (req.method != "GET")
         return page;
      auto                        id = req.query<TicketInfoRequest>().ticket;
      std::optional<SignupTicket> row;
      if (validTicketId(id))
         row = readTicket(id);
      if (!row)
         return page;
      auto secret = holderSecret(req, *row);
      if (!secret)
      {
         if (row->expires <= wallNow())
            row.reset();
         return toHow(row, "other-browser");
      }
      // For the time the ticket has left: none, for one that has expired.
      page->headers.push_back(ticketCookie(*row, row->expires <= wallNow() ? "" : *secret));
      return page;
   }

   // ------------------------------------------------------- account lists

   struct ListReply
   {
      std::vector<char> blob;
      std::uint64_t     version = 0;
      PSIO_REFLECT(ListReply, blob, version)
   };

   struct ListWrite
   {
      std::vector<char> blob;
      std::vector<char> key;  // DER SubjectPublicKeyInfo of the guest key
      std::uint64_t     version = 0;
      std::vector<char> sig;  // 64 bytes, r || s, low S
      PSIO_REFLECT(ListWrite, blob, key, version, sig)
   };

   // What the writer of an account list signs (its SHA-256):
   //
   //    "psibase account list\n" <locator, lowercase hex> "\n" <version, decimal> "\n"
   //    <SHA-256 of the blob, lowercase hex>
   std::string listMessage(std::string_view locator, std::uint64_t version, std::span<const char> blob)
   {
      auto hash = sha256(blob.data(), blob.size());
      return "psibase account list\n" + std::string{locator} + "\n" + std::to_string(version) +
             "\n" + hexOf({reinterpret_cast<const char*>(hash.data()), hash.size()});
   }

   // 32 bytes as lowercase hex
   bool validLocator(std::string_view text)
   {
      return text.size() == 64 && std::ranges::all_of(text, [](char c) {
                return (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f');
             });
   }

   // The guest id RTransact gives the session of this guest key: see
   // SessionInfo in RTransact.hpp.
   std::string guestIdOf(std::span<const char> key)
   {
      return sha256Hex({key.data(), key.size()}).substr(0, 32);
   }

   // Counts a write attempt by `guest`. Returns nothing if it is within the
   // limit, or else how many seconds remain until the next one is.
   std::optional<std::int64_t> countListWrite(std::string_view guest)
   {
      std::optional<std::int64_t> wait;
      auto                        now = wallNow();
      PSIBASE_SUBJECTIVE_TX
      {
         wait.reset();
         auto table = XSignup{}.open<SignupListWritesTable>();
         // Windows that have ended are forgotten, whoever they were for, so
         // the table holds only identities that wrote recently.
         std::vector<SignupListWrites> ended;
         for (auto row : table.getIndex<1>())
         {
            if (row.window_start + listWriteWindow > now)
               break;
            ended.push_back(std::move(row));
         }
         for (const auto& row : ended)
            table.remove(row);

         auto row = table.get(std::string{guest});
         if (!row)
            table.put(SignupListWrites{std::string{guest}, now, 1});
         else if (row->writes < maxListWritesPerWindow)
         {
            ++row->writes;
            table.put(*row);
         }
         else
         {
            auto left = std::chrono::duration_cast<std::chrono::seconds>(
                row->window_start + listWriteWindow - now);
            wait = std::max<std::int64_t>(left.count(), 1);
         }
      }
      return wait;
   }

   HttpReply serveList(const HttpRequest& req, std::string_view locator)
   {
      if (!validLocator(locator))
         return fail(req, HttpStatus::badRequest, "Malformed locator.");
      auto table = XSignup{}.open<SignupAccountListTable>();

      if (req.method == "GET")
      {
         // Whoever can compute the locator may read: it comes from the passkey.
         std::optional<SignupAccountList> row;
         PSIBASE_SUBJECTIVE_TX
         {
            row = table.get(std::string{locator});
         }
         if (!row)
            return fail(req, HttpStatus::notFound, "No such list.");
         return json(req, ListReply{std::move(row->blob), row->version});
      }
      if (req.method != "PUT")
         return HttpReply::methodNotAllowed(req);
      if (req.contentType != "application/json")
         return fail(req, HttpStatus::unsupportedMediaType, "Content-Type must be application/json");

      // Writing takes a passkey session: the node keeps what is written.
      auto guest = to<RTransact>().getSession(req).guest;
      if (guest.empty())
         return fail(req, HttpStatus::unauthorized, "Sign in with your passkey first.");
      if (req.body.size() > maxListWriteBody)
         return fail(req, HttpStatus::contentTooLarge, "That is too long to be an account list.");

      auto body = psio::from_ijson<ListWrite>(req.body);
      if (body.blob.size() != accountListSize)
         return fail(req, HttpStatus::badRequest,
                     "An account list is exactly " + std::to_string(accountListSize) + " bytes.");
      if (body.sig.size() != 64)
         return fail(req, HttpStatus::badRequest, "Malformed signature.");
      auto verifier = verifierFor(body.key);
      if (!verifier)
         return fail(req, HttpStatus::badRequest, "Unsupported public key.");
      // The key that signs the write is the one the session was opened with,
      // so a list has one owner: a passkey identity.
      if (guestIdOf(body.key) != guest)
         return fail(req, HttpStatus::forbidden, "That key is not this session's.");

      if (auto wait = countListWrite(guest))
      {
         // The status list has no 429.
         auto reply = fail(req, HttpStatus::serviceUnavailable,
                           "Too many changes to your account list. Try again later.");
         reply.headers.push_back({"Retry-After", std::to_string(*wait)});
         return reply;
      }

      std::optional<SignupAccountList> existing;
      PSIBASE_SUBJECTIVE_TX
      {
         existing = table.get(std::string{locator});
      }
      // The first writer owns the locator, and versions only go up.
      auto mine = [&](const SignupAccountList& row)
      {
         return row.guest == guest &&
                std::ranges::equal(row.key, body.key, {}, {},
                                   [](char c) { return static_cast<unsigned char>(c); });
      };
      if (existing)
      {
         if (!mine(*existing))
            return fail(req, HttpStatus::forbidden, "This list belongs to another passkey.");
         if (body.version <= existing->version)
            return fail(req, HttpStatus::conflict,
                        "The list is already at version " + std::to_string(existing->version) + ".");
      }

      // Aborts the request if the signature is not this key's over this write.
      auto message = listMessage(locator, body.version, body.blob);
      Actor<VerifyInterface> verify(XSignup::service, *verifier);
      verify.verifySys(sha256(message.data(), message.size()), Claim{*verifier, body.key}, body.sig);

      enum { stored, changed, full } result = stored;
      PSIBASE_SUBJECTIVE_TX
      {
         // Another write may have landed since the checks above.
         result = stored;
         if (auto current = table.get(std::string{locator}))
         {
            if (!mine(*current) || current->version >= body.version)
               result = changed;
         }
         else
         {
            std::size_t held = 0;
            for (auto row : table.getIndex<1>().subindex(guest))
               if (++held >= maxListsPerGuest)
                  break;
            if (held >= maxListsPerGuest)
               result = full;
         }
         if (result == stored)
            table.put(SignupAccountList{.locator = std::string{locator},
                                        .blob    = body.blob,
                                        .key     = {body.key.begin(), body.key.end()},
                                        .version = body.version,
                                        .guest   = guest});
      }
      if (result == full)
         return fail(req, HttpStatus::forbidden, "This passkey already keeps as many lists as it may.");
      if (result == changed)
         return fail(req, HttpStatus::conflict, "The list changed. Read it and try again.");
      return json(req, ListReply{{}, body.version});
   }

   // ------------------------------------------- the sponsor as partner

   struct PartnerRequest
   {
      AccountNumber           account;
      std::optional<KeyInput> owner;
      std::optional<KeyInput> active;
      PSIO_REFLECT(PartnerRequest, account, owner, active)
   };

   // The node's sponsor is the recovery partner of the accounts it created.
   // A guest holding a recovery grant for an account (see serveStart and
   // onUser) gets one transaction, signed by the sponsor, that acts on it.
   HttpReply servePartner(const HttpRequest& req, const SessionInfo& session, std::string_view what)
   {
      auto body   = psio::from_ijson<PartnerRequest>(req.body);
      auto config = readConfig();
      if (!sponsorReady(config))
         return fail(req, HttpStatus::serviceUnavailable, "This node has no sponsor account.");

      auto grant = grantOf(session.guest);
      if (!grant || grant->account != body.account)
         return fail(req, HttpStatus::forbidden,
                     "Sign in with the provider the account was created with first.");

      auto record = recordOf(body.account);
      if (!record)
         return fail(req, HttpStatus::notFound, "No such account.");
      if (record->partner != config.sponsor)
         return fail(req, HttpStatus::forbidden,
                     "This node's sponsor is not that account's recovery partner.");

      using AuthSig::AccountState;
      Action act{.sender = config.sponsor, .service = AuthSig::AuthSig::service};
      if (what == "confirm" || what == "reject")
      {
         if (record->state != AccountState::paused || !record->pending)
            return fail(req, HttpStatus::conflict, "That account has no pending change.");
         act.method  = MethodNumber{what};
         act.rawData = psio::to_pssz(std::tuple{body.account});
      }
      else if (what == "end-pause")
      {
         if (record->state != AccountState::paused)
            return fail(req, HttpStatus::conflict, "That account is not paused.");
         if (record->pending)
            return fail(req, HttpStatus::conflict,
                        "That account has a pending change: confirm or reject it.");
         act.method  = MethodNumber{"endPause"};
         act.rawData = psio::to_pssz(std::tuple{body.account});
      }
      else
      {
         if (record->state != AccountState::frozen)
            return fail(req, HttpStatus::conflict, "That account is not frozen.");
         auto owner  = body.owner ? body.owner->spec() : std::nullopt;
         auto active = body.active ? body.active->spec() : std::nullopt;
         if (!owner || !active)
            return fail(req, HttpStatus::badRequest, "New owner and active keys are needed.");
         act.method  = MethodNumber{"unfreezeWith"};
         act.rawData = psio::to_pssz(std::tuple{body.account, *owner, *active});
      }

      // One transaction per grant.
      PSIBASE_SUBJECTIVE_TX
      {
         XSignup{}.open<SignupRecoveryGrantTable>().erase(session.guest);
      }
      auto trx = to<XKeys>().signTxFor(std::vector<Action>{std::move(act)}, creationSeconds);
      return json(req, CreateReply{psio::to_pssz(trx), creationSeconds});
   }

   // --------------------------------------------------------------- admin

   struct SponsorInfo
   {
      AccountNumber account;
      std::string   key;
      bool          ready = false;
      PSIO_REFLECT(SponsorInfo, account, attr(key, utf8), ready)
   };

   std::optional<HttpReply> serveAdmin(const HttpRequest& req, std::optional<std::int32_t> socket)
   {
      auto target = req.path();
      if (target != "/config" && target != "/sponsor")
         return std::nullopt;
      // Before the check: see adminPreflight
      if (req.method == "OPTIONS")
         return adminPreflight(req, "GET, PUT, OPTIONS");
      if (auto denied = to<XAdmin>().checkAuth(req, socket))
         return denied;
      auto headers = adminCors(req);

      if (target == "/sponsor")
      {
         if (req.method != "GET")
            return HttpReply::methodNotAllowed(req);
         auto        config = readConfig();
         auto        key    = sponsorKey();
         SponsorInfo info{.account = config.sponsor,
                          .key     = AuthSig::SubjectPublicKeyInfoText::text(key),
                          .ready   = sponsorReady(config)};
         HttpReply   reply{.contentType = "application/json", .headers = std::move(headers)};
         psio::to_ijson(info, reply.body);
         return reply;
      }

      if (req.method == "PUT")
      {
         if (req.contentType != "application/json")
            return failNoCors(HttpStatus::unsupportedMediaType,
                              "Content-Type must be application/json");
         auto config = psio::from_ijson<SignupConfig>(req.body);
         auto old    = readConfig();
         // A secret that is not sent stays as it was, so a config read back
         // with its secrets hidden can be edited and written again.
         for (auto& p : config.providers)
            if (!p.client_secret)
               for (const auto& q : old.providers)
                  if (q.name == p.name)
                     p.client_secret = q.client_secret;
         PSIBASE_SUBJECTIVE_TX
         {
            XSignup{}.open<SignupConfigTable>().put(config);
         }
         return HttpReply{.headers = std::move(headers)};
      }
      if (req.method != "GET")
         return HttpReply::methodNotAllowed(req);
      auto config = readConfig();
      for (auto& p : config.providers)
         p.client_secret.reset();
      HttpReply reply{.contentType = "application/json", .headers = std::move(headers)};
      psio::to_ijson(config, reply.body);
      return reply;
   }
}  // namespace

auto XSignup::serveSys(HttpRequest request, std::optional<std::int32_t> socket)
    -> std::optional<HttpReply>
{
   check(getSender() == XHttp::service, "Wrong sender");
   check(socket.has_value(), "Missing socket");

   if (auto reply = serveAdmin(request, socket))
      return reply;

   auto target = request.path();
   // The vault's pages only, and no session: the ticket, from the browser
   // it was issued to.
   if (target == "/finalise")
      return serveFinalise(request, *socket);
   if (target == "/name")
      return serveNamePage(request);
   // This host's own pages, and what they ask before there is any session
   if (auto page = servePage(request, target))
      return page;
   if (request.method != "OPTIONS" && target == "/begin")
      return serveBegin(request, socket);
   if (request.method != "OPTIONS" && target == "/ticket/info")
      return serveTicketInfo(request);
   if (request.method == "OPTIONS")
   {
      HttpReply preflight{.headers = cors(request)};
      // Its answer sets the ticket's cookie (serveTicket).
      if (target == "/ticket")
         allowCredentials(preflight.headers);
      return preflight;
   }

   if (target == "/oauth/callback")
   {
      if (request.method != "GET")
         return HttpReply::methodNotAllowed(request);
      return serveCallback(request, socket);
   }

   if (target.starts_with("/list/"))
      return serveList(request, std::string_view{target}.substr(6));

   // Everything else is the sign-in page acting for a guest.
   auto session = to<RTransact>().getSession(request);

   if (target == "/status")
   {
      if (request.method != "GET")
         return HttpReply::methodNotAllowed(request);
      return serveStatus(request, session);
   }

   if (target == "/check_name")
   {
      if (request.method != "GET")
         return HttpReply::methodNotAllowed(request);
      // No session needed: whether a name exists is public chain state, and
      // a visitor picks a name before they have a passkey to sign in with.
      return serveCheckName(request);
   }

   if (target == "/oauth/start" || target == "/oauth/finish" || target == "/create" ||
       target == "/ticket" || target.starts_with("/partner/"))
   {
      if (request.method != "POST")
         return HttpReply::methodNotAllowed(request);
      if (request.contentType != "application/json")
         return fail(request, HttpStatus::unsupportedMediaType,
                     "Content-Type must be application/json");
      if (session.guest.empty())
         return fail(request, HttpStatus::unauthorized, "Sign in with your passkey first.");
      if (target == "/oauth/start")
         return serveStart(request, socket, session);
      if (target == "/oauth/finish")
         return serveFinish(request, socket, session);
      if (target == "/create")
         return serveCreate(request, session);
      if (target == "/ticket")
         return serveTicket(request, session);
      auto what = std::string_view{target}.substr(9);
      if (what == "confirm" || what == "reject" || what == "end-pause" || what == "unfreeze")
         return servePartner(request, session, what);
      return std::nullopt;
   }

   return std::nullopt;
}

void XSignup::onToken(std::int32_t socket, HttpReply reply)
{
   check(getSender() == XHttp::service, "Wrong sender");
   auto pending  = takePending(socket);
   auto provider = findProvider(readConfig(), pending.provider);
   auto body     = parseJson(reply);
   auto token    = body ? jsonText(*body, "access_token") : std::nullopt;
   if ((!provider || !token) && pending.ticket)
      return ticketFailed(pending);
   if (!provider || !token)
   {
      replyToBrowser(pending, failNoCors(HttpStatus::badGateway,
                                         "The sign-in provider did not accept the sign-in."));
      return;
   }
   // The token is used once, here, and never stored.
   auto outbound =
       sendTo(*provider->user_url,
              HttpRequest{.method  = "GET",
                          .headers = {{"Authorization", "Bearer " + *token},
                                      {"Accept", "application/json"},
                                      {"User-Agent", "psibase-node"}}});
   track(outbound, MethodNumber{"onUser"}, std::move(pending));
}

void XSignup::onUser(std::int32_t socket, HttpReply reply)
{
   check(getSender() == XHttp::service, "Wrong sender");
   auto pending  = takePending(socket);
   auto provider = findProvider(readConfig(), pending.provider);
   auto body     = parseJson(reply);
   auto subject  = body && provider ? jsonText(*body, *provider->id_field) : std::nullopt;
   if ((!subject || subject->empty()) && pending.ticket)
      return ticketFailed(pending);
   if (!subject || subject->empty())
   {
      replyToBrowser(pending, failNoCors(HttpStatus::badGateway,
                                         "The sign-in provider did not say who you are."));
      return;
   }
   auto handle = jsonText(*body, *provider->handle_field).value_or(*subject);
   if (pending.ticket)
      return ticketVerified(pending, *subject, handle);
   if (pending.recover)
   {
      // The identity is not linked to this guest (who may hold a new
      // passkey): it only has to be the one the account was created with.
      if (!createdWith(pending.provider, *subject, *pending.recover))
      {
         replyToBrowser(pending, failNoCors(HttpStatus::forbidden, notCreatedWith));
         return;
      }
      putGrant(pending.guest, *pending.recover);
      HttpReply granted{.contentType = "application/json"};
      psio::to_ijson(RecoveryReply{describe(*grantOf(pending.guest))}, granted.body);
      replyToBrowser(pending, std::move(granted));
      return;
   }
   if (auto error = linkGuest(pending.provider, *subject, handle, pending.guest))
   {
      replyToBrowser(pending, failNoCors(HttpStatus::conflict, *error));
      return;
   }
   HttpReply ok{.contentType = "application/json"};
   psio::to_ijson(LinkInfo{pending.provider, handle, std::nullopt, std::nullopt}, ok.body);
   replyToBrowser(pending, std::move(ok));
}

void XSignup::onError(std::int32_t socket, std::optional<HttpReply> reply)
{
   check(getSender() == XHttp::service, "Wrong sender");
   auto pending = takePending(socket);
   if (pending.ticket)
      return ticketFailed(pending);
   replyToBrowser(pending, failNoCors(HttpStatus::badGateway,
                                      "Could not reach the sign-in provider."));
}

void XSignup::onLate(std::uint64_t)
{
   check(getSender() == XTimer::service, "Wrong sender");
   std::vector<std::int32_t> late;
   auto                      now = monotonicNow();
   PSIBASE_SUBJECTIVE_TX
   {
      late.clear();
      for (auto row : open<SignupPendingRequestTable>().getIndex<0>())
         if (row.ticket && row.deadline <= now)
            late.push_back(row.socket);
   }
   // Closing the request to the provider ends it as one that could not be
   // reached (onError), which answers the browser.
   for (auto socket : late)
      to<XHttp>().asyncClose(socket);
}

void XSignup::onPoll(std::uint64_t)
{
   check(getSender() == XTimer::service, "Wrong sender");
   pollFinalise();
}

PSIBASE_DISPATCH(XSignup)
