#include <services/local/XSignup.hpp>

#include <SignupPages.hpp>

#include <algorithm>
#include <cstring>
#include <format>
#include <psibase/HttpHeaders.hpp>
#include <psibase/base64.hpp>
#include <psibase/checker.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/verifier.hpp>
#include <psio/json_value.hpp>
#include <psio/to_hex.hpp>
#include <services/local/XAdmin.hpp>
#include <services/local/XDb.hpp>
#include <services/local/XHttp.hpp>
#include <services/local/NodeVault.hpp>
#include <services/local/VaultSign.hpp>
#include <services/local/XSignupAsksBilling.hpp>
#include <services/local/XSignupAsksInvite.hpp>
#include <services/local/XTimer.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/HttpServerRequest.hpp>
#include <services/system/RTransact.hpp>
#include <services/system/Transact.hpp>
#include <services/user/Tokens.hpp>
#include <type_traits>

using namespace psibase;
using namespace LocalService;
using namespace SystemService;
using AuthSig::SubjectPublicKeyInfo;
using UserService::Tokens;
// What is asked of the service that bills, if `transact` names one
// (services/local/XSignupAsksBilling.hpp).
using Billing = AsksBilling::BillingAsked;

namespace
{
   constexpr auto supervisor     = AccountNumber{"supervisor"};
   constexpr auto signInPage     = "/sign-in.html";
   constexpr auto authRequestTtl = std::chrono::minutes(10);
   // How long a transaction this service signs for a browser to push stays
   // valid, counted from the time of the head block it was signed at
   // (x-keys; the chain's time, not this computer's clock): the most a
   // signer may give a transaction that is not sequenced, since the chain
   // accepts an expiration at most `hashWindow` after the time of the block
   // that takes it (gofractally/psibase#2512). The browser sends the
   // transaction at once; one that waited longer is refused as expired and
   // does nothing.
   constexpr auto partnerSeconds = static_cast<std::uint32_t>(hashSignAhead.count());
   // What a visitor is told where sign-up needs a key or a secret of the
   // node's vault and the vault is locked (a node that restarted, until its
   // administrator signs in) or not made
   constexpr auto lockedText =
       "Sign-up is not available right now: this node is waiting for its administrator to sign "
       "in.";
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
   // The accounts service refuses a shorter name to an ordinary sender
   // (MIN_ALLOWED_ACCOUNT_LENGTH in Accounts.cpp). No name market is built
   // that could sell one: gofractally/psibase#2784 asks for it.
   constexpr std::size_t minAccountNameLength = 8;

   // A ticket lives this long after the last step of its sign-up.
   constexpr auto ticketTtl = std::chrono::minutes(60);
   // How long a transaction the node signs as the inviting account and
   // pushes itself stays valid, counted as `partnerSeconds` is: all a
   // signer may give, for a chain whose next block is slow.
   constexpr auto inviterSeconds = static_cast<std::uint32_t>(hashSignAhead.count());
   // How long a provider is waited for when the browser has come back from
   // it for a ticket: the browser waits meanwhile, in a navigation.
   constexpr auto providerWait = std::chrono::seconds(15);
   // The most tickets whose provider step is not complete that are kept at
   // once, whoever made them: /begin makes one for anybody who asks. One
   // more takes the place of the one that expires first.
   constexpr std::uint32_t maxStartedTickets = 4096;
   // A provider's name and a ticket are well under this.
   constexpr std::size_t maxBeginBody = 4096;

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
      return p.client_id && p.authorize_url && p.token_url && p.user_url && p.id_field &&
             p.handle_field && p.scope;
   }

   // A PROVIDER'S CLIENT SECRET IS IN THE NODE'S VAULT, under this
   // service's name for the provider (`x-signup.<provider's name>`): an
   // administrator sets it at the admin page, with a touch of the passkey
   // (rust/node/psinode/VAULT.md). It is in no configuration, file or
   // variable, and it is read when it is used. Where the vault is locked
   // or holds none, the provider is not offered: nothing stands in.
   std::optional<std::string> providerSecret(std::string_view name, std::string& why)
   {
      return NodeVault::secret(name, why);
   }

   // A provider that can be used now: its settings, and its secret
   struct ReadyProvider : SignupProvider
   {
      std::string secret;
   };

   std::optional<ReadyProvider> findProvider(const SignupConfig& config, std::string_view name)
   {
      for (const auto& p : config.providers)
      {
         if (p.name == name)
         {
            auto full = withDefaults(p);
            if (!usable(full))
               return std::nullopt;
            std::string why;
            auto        secret = providerSecret(full.name, why);
            if (!secret)
               return std::nullopt;
            return ReadyProvider{std::move(full), std::move(*secret)};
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
      // https, but on the node's UNIX socket: there a proxy that serves TLS
      // for the node says how its own client came (X-Forwarded-Proto), and
      // with no such word the scheme is the socket's own, http. On a TLS
      // connection the header is whatever a client wrote and is not read:
      // a client does not choose the scheme of the addresses the node
      // writes. (A node has no listener without TLS but its UNIX socket.)
      std::string scheme = "https://";
      if (socket && !to<XHttp>().isSecure(*socket))
      {
         if (auto proto = forwardedProto(req))
            scheme = *proto + "://";
         else
            scheme = "http://";
      }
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

   // Whether a service is deployed on `account`
   bool hasCode(AccountNumber account)
   {
      auto mode   = KvMode::read;
      auto prefix = std::span<const char>();
      auto native = Native::Tables{to<XDb>().open(DbId::native, prefix, mode), mode};
      return native.open<CodeTable>().get(account).has_value();
   }

   // WHO BILLS ON THIS NETWORK: `transact` says (`getBillingService`), and
   // this service names no billing account of its own. The null account:
   // NOBODY BILLS. A default chain of the base system is such a network:
   // it has no billing service, no fuel, and no token resources are billed
   // in. Whether some account holds a billing service's code says nothing
   // of this: an account bills when `transact` names it.
   //
   // The account named is asked by this service's own statement of what
   // it asks (XSignupAsksBilling.hpp), whatever its name:
   // `get_billing_token` and `is_billing_enabled`.
   //
   // Only where chainIsBooted. (A call that fails aborts the request: a
   // read of who bills that fails is never taken for "nobody bills".)
   AccountNumber whoBills()
   {
      return to<Transact>().getBillingService();
   }
   constexpr auto nobodyBillsAccept =
       "Nobody bills on this network, so it names no token: there is nothing for the inviting "
       "account to accept.";
   constexpr auto noTokenText =
       "This network bills in no token yet: there is nothing for the inviting account to accept.";

   // ------------------------------------------------- the inviting account

   // THE KEY THIS NODE SIGNS AS THE INVITING ACCOUNT WITH IS IN THE NODE'S
   // VAULT (`x-signup.inviter`; rust/node/psinode/VAULT.md, section 7). This
   // service holds no key and no file of one: it asks the vault for the
   // public half and for signatures. A vault that is locked (a node that
   // restarted, until its administrator signs in) or not made gives
   // neither, and sign-up is not available then: nothing stands in.
   constexpr std::string_view inviterKeyName = "inviter";

   // Why the vault gives no key, in words for a person
   std::string vaultWords(const std::string& why)
   {
      return "This node's keys are locked until its administrator signs in (" + why + ").";
   }

   std::optional<SubjectPublicKeyInfo> inviterKey(std::string& why)
   {
      auto der = NodeVault::spki(inviterKeyName, why);
      if (!der)
         return {};
      return SubjectPublicKeyInfo{{der->begin(), der->end()}};
   }

   // Whether the inviting account exists on chain with this node's key.
   bool inviterReady(const SignupConfig& config)
   {
      std::string why;
      auto        key = inviterKey(why);
      if (!key)
         return false;
      // It signs with the key the vault holds for it: either of its keys.
      auto record = recordOf(config.inviter);
      return record && (record->active.key.data == key->data || record->owner.key.data == key->data);
   }

   constexpr std::string_view issuerKeyName = "issuer";

   constexpr auto noServiceText =
       "Sign-up by invitation is closed: this host has no invite service set.";
   constexpr auto noCampaignText =
       "Sign-up by invitation is closed: this host has no campaign set to issue invitations for.";
   constexpr auto noLimitsText =
       "Sign-up by invitation is closed: this host's limits on invitations are not set.";
   constexpr auto noIssuerKeyText =
       "Sign-up by invitation is closed: this host's vault gives no key to sign invitations with.";
   constexpr auto issuerKeyFormText =
       "Sign-up by invitation is closed: the key this host signs invitations with is not a "
       "P-256 key.";
   constexpr auto limitReachedText =
       "Sign-up by invitation is closed for now: this host has given all the invitations its "
       "limit allows. Come back later.";

   // SAFETY: ONLY THE PUBLIC POINT OF THE ISSUER KEY IS ASKED OF THE VAULT
   // HERE. Nothing is signed.
   std::optional<std::vector<std::uint8_t>> issuerPoint(std::string& why)
   {
      if (!NodeVault::unlocked())
      {
         why = lockedText;
         return std::nullopt;
      }
      std::string vaultWhy;
      auto        der = NodeVault::spki(issuerKeyName, vaultWhy);
      if (!der)
      {
         why = noIssuerKeyText;
         return std::nullopt;
      }
      auto point = psibase::verifier::ecPoint(
          std::span<const unsigned char>{reinterpret_cast<const unsigned char*>(der->data()),
                                         der->size()},
          psibase::KeyType::secp256r1);
      if (point.size() != 65 || point[0] != 0x04)
      {
         why = issuerKeyFormText;
         return std::nullopt;
      }
      return std::vector<std::uint8_t>(point.begin(), point.end());
   }

   struct Issuing
   {
      AccountNumber             service;
      AccountNumber             campaign;
      std::vector<std::uint8_t> key;
      std::uint32_t             maxPerIdentity = 0;
      std::chrono::seconds      identityWindow{0};
      std::uint32_t             maxInAll = 0;
      std::chrono::seconds      allWindow{0};
   };

   std::optional<Issuing> issuingNow(const SignupConfig& config, std::string& why)
   {
      if (!config.invite_service)
      {
         why = noServiceText;
         return std::nullopt;
      }
      if (!config.campaign)
      {
         why = noCampaignText;
         return std::nullopt;
      }
      if (!config.max_per_identity || !config.identity_window_seconds || !config.max_in_all ||
          !config.all_window_seconds)
      {
         why = noLimitsText;
         return std::nullopt;
      }
      if (!hasCode(*config.invite_service))
      {
         why = "Sign-up by invitation is closed: the invite service this host is set to use, " +
               config.invite_service->str() + ", is not on this network.";
         return std::nullopt;
      }
      auto key = issuerPoint(why);
      if (!key)
         return std::nullopt;
      return Issuing{.service        = *config.invite_service,
                     .campaign       = *config.campaign,
                     .key            = std::move(*key),
                     .maxPerIdentity = *config.max_per_identity,
                     .identityWindow = std::chrono::seconds{*config.identity_window_seconds},
                     .maxInAll       = *config.max_in_all,
                     .allWindow      = std::chrono::seconds{*config.all_window_seconds}};
   }

   bool limitReachedNow(const Issuing& issuing)
   {
      std::optional<SignupHandoffCount> count;
      PSIBASE_SUBJECTIVE_TX
      {
         count = XSignup{}.open<SignupHandoffCountTable>().get({});
      }
      return count && count->window + issuing.allWindow > wallNow() &&
             count->in_window >= issuing.maxInAll;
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

   // Whether the record of the provider identity (provider, subject) names
   // `account`. The development provider checks nothing when it links, and
   // checks nothing here: any identity of it whose record names the
   // account.
   bool createdWith(std::string_view provider, std::string_view subject, AccountNumber account)
   {
      bool found = false;
      PSIBASE_SUBJECTIVE_TX
      {
         found      = false;
         auto table = XSignup{}.open<SignupLinkTable>();
         if (provider == devProvider)
         {
            for (auto row : table.getIndex<1>().subindex(account))
               found = found || row.provider == devProvider;
         }
         else if (auto link = table.get(std::tuple{std::string{provider}, std::string{subject}}))
            found = link->account == account;
      }
      return found;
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
      }
      to<XHttp>().sendReply(pending.client, reply);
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

   // What a provider answered, if it answered 200 with JSON. Anything else
   // is nothing: a provider's page, an empty body or text cut short is ITS
   // answer, and is read as that (the caller takes "nothing" for the
   // provider's refusal). It must not stop this run: the browser that
   // waits for the provider is answered from here and nowhere else.
   std::optional<psio::json_value> parseJson(const HttpReply& reply)
   {
      if (reply.status != HttpStatus::ok)
         return std::nullopt;
      psio::json_value value;
      if (!psio::decode_json_checked(psio::ijson{}, std::span<const char>{reply.body}, value).ok())
         return std::nullopt;
      return value;
   }

   // ------------------------------------------------------------- session

   // WHO A REQUEST IS FROM, for every road of this service that asks: the
   // one read of a session here. A session cookie is nobody, account or
   // guest, where it came with a request naming another origin, or with
   // one that names none and that the browser labels as caused by a page
   // of another host (`nodeSessionSpeaks`, services/system/
   // HttpServerRequest.hpp): a browser adds this host's cookie to what a
   // page of any host of the network asks of it. The sign-in page sends
   // its session as a token in a header, which counts wherever it is sent
   // from. A cookie counts on a request of this host's own page, on a link
   // the person followed, and on one that names no page at all (a program
   // that is no browser).
   SessionInfo sessionThatSpeaks(const HttpRequest& req)
   {
      auto session = to<RTransact>().getSession(req);
      if (!http_detail::nodeSessionSpeaks(session.bearer, req))
      {
         session.user.reset();
         session.guest.clear();
      }
      return session;
   }

   // -------------------------------------------------------------- status

   struct ProviderInfo
   {
      std::string name;
      std::string label;
      PSIO_REFLECT(ProviderInfo, attr(name, utf8), attr(label, utf8))
   };

   struct Status
   {
      bool open = false;
      // While it is not open for a reason a visitor can be told: the reason
      std::string               why;
      std::vector<ProviderInfo> providers;
      std::string               guest;
      // The recovery grant this guest holds, if any
      std::optional<RecoveryInfo> recovery;
      // The inviting account: the recovery partner of the accounts whose
      // record names it. Public: it is in every such account's record.
      AccountNumber inviter;
      // This host's name, as its visitors reach it
      std::string                  host;
      std::optional<AccountNumber> invite_service;
      PSIO_REFLECT(Status,
                   open,
                   attr(why, utf8),
                   providers,
                   attr(guest, utf8),
                   recovery,
                   inviter,
                   attr(host, utf8),
                   invite_service)
   };

   HttpReply serveStatus(const HttpRequest& req, const SessionInfo& session)
   {
      auto   config = readConfig();
      Status status{.guest = session.guest};
      status.inviter        = config.inviter;
      status.host           = to<XHttp>().rootHost(req.host);
      status.invite_service = config.invite_service;
      if (chainIsBooted())
      {
         std::string why;
         auto        issuing = config.open ? issuingNow(config, why) : std::nullopt;
         bool        full    = issuing && limitReachedNow(*issuing);
         if (full)
            why = limitReachedText;
         status.open = issuing.has_value() && !full;
         if (config.open && !status.open)
            status.why = std::move(why);
      }
      // A provider is offered while its secret can be read (see providerSecret)
      for (const auto& p : config.providers)
         if (auto ready = findProvider(config, p.name))
            status.providers.push_back({ready->name, *ready->label});
      if (config.dev_provider)
         status.providers.push_back({devProvider, devProviderLabel});
      if (!session.guest.empty())
         if (auto grant = grantOf(session.guest))
            status.recovery = describe(*grant);
      return json(req, status);
   }

   // --------------------------------------------------------------- oauth

   struct RecoveryReply
   {
      RecoveryInfo recovery;
      PSIO_REFLECT(RecoveryReply, recovery)
   };

   constexpr auto notCreatedWith = "That account was not invited with this sign-in.";

   struct StartRequest
   {
      std::string provider;
      std::string browser;
      std::string resume;
      // "recover", with `account`: the one thing a guest signs in for here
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
      // Where to send the browser; empty when nothing more is needed.
      std::string url;
      // Set when a recovery was granted without leaving the page
      std::optional<RecoveryInfo> recovery;
      PSIO_REFLECT(StartReply, attr(url, utf8), recovery)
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
   std::int32_t requestToken(const ReadyProvider& provider, const SignupAuthRequest& started)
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
         auto credentials = *provider.client_id + ":" + provider.secret;
         headers.push_back({"Authorization", "Basic " + toBase64(credentials)});
      }
      else
      {
         form = formEncode({{"grant_type", "authorization_code"},
                            {"client_id", *provider.client_id},
                            {"client_secret", provider.secret},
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
      // A guest signs in here for one thing: to prove being the owner of an
      // account, so that the inviting account acts as its recovery partner.
      // (A sign-up has no session: it begins on this host's own page,
      // /begin.) A node that has stopped inviting still stands by the
      // accounts it invited.
      if (!body.purpose || *body.purpose != "recover")
         return fail(req, HttpStatus::badRequest, "Unknown purpose.");
      if (!body.account || *body.account == AccountNumber{})
         return fail(req, HttpStatus::badRequest, "Which account?");
      auto recover = body.account;

      if (body.provider == devProvider)
      {
         if (!config.dev_provider)
            return fail(req, HttpStatus::notFound, "Unknown sign-in provider.");
         if (!createdWith(devProvider, session.guest, *recover))
            return fail(req, HttpStatus::forbidden, notCreatedWith);
         putGrant(session.guest, *recover);
         return json(req, StartReply{.recovery = describe(*grantOf(session.guest))});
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

   // --------------------------------------------------------------- names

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

   // A transaction the inviting account signed, for the browser to push
   struct TransactionReply
   {
      // A packed SignedTransaction
      std::vector<char> transaction;
      std::uint32_t     valid_seconds;
      PSIO_REFLECT(TransactionReply, transaction, valid_seconds)
   };

   constexpr auto nameTaken = "That name is taken.";

   // Why text cannot be the name of a new account whoever has which
   // accounts, or nothing if it can.
   std::optional<std::string> nameShapeProblem(std::string_view text)
   {
      if (text.size() < minAccountNameLength)
         return "Names need at least " + std::to_string(minAccountNameLength) + " characters.";
      if (text.size() > 24)
         return "Names can have at most 24 characters.";
      if (!isAccountName(text) || text.front() < 'a' || text.front() > 'z' || text.starts_with("x-"))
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
      bool taken = false;
      // (the name the account's number is written with: `<primary>+N`
      // for a sub-account, whatever label it has)
      if (!text.empty() && !text.starts_with('#') && isAccountNumberText(text))
         taken = numberedName(name) == text;
      return json(req, NameReply{!problem, problem.value_or(""), taken});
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

   // Makes the ticket of a new sign-up. With `link` the provider step is
   // already complete (the development provider, which has none). Without
   // it the ticket is `started`: it is verified when the browser comes back
   // from the provider (ticketVerified).
   IssuedTicket issueTicket(const std::optional<SignupLink>& link,
                            std::string                      id = newTicketId())
   {
      auto         now    = wallNow();
      auto         secret = newTicketId();
      SignupTicket ticket{.ticket  = std::move(id),
                          .expires = now + ticketTtl,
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
         if (ticket.state == SignupTicket::started)
         {
            // As many unverified tickets as may be kept: this one takes the
            // place of the one that expires first.
            auto count = XSignup{}.open<SignupTicketCountTable>().get({}).value_or(
                SignupTicketCount{});
            std::optional<SignupTicket> oldest;
            if (count.started >= maxStartedTickets)
               for (auto row : table.getIndex<2>().subindex(SignupTicket::started))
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

   std::optional<std::uint32_t> tokenToAccept(std::string& why)
   {
      auto billing = whoBills();
      if (billing == AccountNumber{})
      {
         why = nobodyBillsAccept;
         return std::nullopt;
      }
      if (!hasCode(billing) || !hasCode(Tokens::service))
      {
         why = noTokenText;
         return std::nullopt;
      }
      auto bills = to<Billing>(billing);
      auto token = bills.get_billing_token();
      if (!token || !bills.is_billing_enabled() || !to<Tokens>().getToken(*token))
      {
         why = noTokenText;
         return std::nullopt;
      }
      return token;
   }

   Action actionAs(AccountNumber     sender,
                   AccountNumber     service,
                   std::string_view  method,
                   std::vector<char> data)
   {
      return Action{.sender  = sender,
                    .service = service,
                    .method  = MethodNumber{method},
                    .rawData = std::move(data)};
   }

   // Signs as the inviting account, with its key in the node's vault, and
   // hands the transaction to the node, as it takes a pushed one. False,
   // with the vault's reason, where the vault signs nothing (locked).
   bool submitAsInviter(std::vector<Action> actions, std::string& why)
   {
      auto trx = VaultSign::transaction(inviterKeyName, std::move(actions), inviterSeconds, why);
      if (!trx)
         return false;
      to<RTransact>().submit(std::move(*trx));
      return true;
   }

   struct ErrorLine
   {
      std::string error;
      std::string code;
      PSIO_REFLECT(ErrorLine, attr(error, utf8), attr(code, utf8))
   };

   constexpr auto closedText = "This network isn't inviting new accounts right now.";
   // What is closed because the node's vault is locked says so
   std::string_view closedWords()
   {
      return NodeVault::unlocked() ? std::string_view{closedText} : std::string_view{lockedText};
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

   // ------------------------------------------------------ the own pages

   // What the service's page may do: load this host's scripts and styles
   // and ask this host, and nothing else. It is framed by nobody and posts
   // no forms. (`img-src data:` is for the page's own empty icon,
   // `<link rel="icon" href="data:,">`, which keeps a browser from asking
   // for /favicon.ico: without it every load of the page logged a policy
   // violation. An image from a data: address loads nothing from
   // anywhere.)
   constexpr auto pagePolicy =
       "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src data:; "
       "form-action 'none'; frame-ancestors 'none'; base-uri 'none'";

   // The page and what it loads (ui/src, written into SignupPages.hpp by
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
          {"/how.js", "text/javascript", SignupPages::how_js, false},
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

   // An answer to one of the page's own requests: read by this host's page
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

   // Whether the request is this host's own page asking in JSON; if not,
   // the reply that says so.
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

   constexpr auto        notAskedHereText   = "Only the invite service's own page asks this.";
   constexpr auto        notAnAskText       = "That is not a request for an invitation.";
   constexpr auto        handoffUnknownText = "This sign-up is not known here. Start again.";
   constexpr auto        handoffSpentText =
       "This sign-up was used for an invitation already. Start again.";
   constexpr auto handoffExpiredText = "This sign-up has expired. Start again.";
   constexpr auto serviceAnswerText =
       "The invite service's answer was not an invitation this host can sign. Start again.";
   constexpr auto          notSignedText = "This host could not sign the invitation. Start again.";
   constexpr std::size_t   maxInviteBody = 1024;
   constexpr std::size_t   handoffSize   = 32;
   constexpr std::uint32_t maxStatementAnswer = 1024;

   static_assert(std::is_same_v<decltype(AsksInvite::HostStatement::refused),
                                decltype(SignupInvitation::refused)>,
                 "the invite service's code is handed on as it came");

   void removeHandoffs(TimePointUSec now, bool every = false)
   {
      auto                       table = XSignup{}.open<SignupHandoffTable>();
      std::vector<SignupHandoff> gone;
      for (auto row : table.getIndex<1>())
      {
         if (!every && row.expires > now)
            break;
         gone.push_back(std::move(row));
      }
      for (const auto& row : gone)
         table.remove(row);
   }

   HttpReply inviteSays(HttpStatus status, std::string_view sentence, std::string_view origin = {})
   {
      HttpReply reply{.status      = status,
                      .contentType = "text/plain",
                      .body        = std::vector<char>(sentence.begin(), sentence.end()),
                      .headers     = {{"Cache-Control", "no-store"}}};
      if (!origin.empty())
      {
         reply.headers.push_back({"Access-Control-Allow-Origin", std::string{origin}});
         reply.headers.push_back({"Vary", "Origin"});
      }
      return reply;
   }

   HttpReply serveInvite(const HttpRequest& req)
   {
      auto config = readConfig();
      if (!config.invite_service)
         return inviteSays(HttpStatus::serviceUnavailable, noServiceText);
      auto origin = originOf(req, *config.invite_service);
      if (!origin)
         return inviteSays(HttpStatus::forbidden, notAskedHereText);
      if (req.method == "OPTIONS")
      {
         HttpReply reply{.headers = {{"Access-Control-Allow-Origin", *origin},
                                     {"Access-Control-Allow-Methods", "POST"},
                                     {"Vary", "Origin"},
                                     {"Cache-Control", "no-store"}}};
         if (auto wanted = req.getHeader("access-control-request-headers"))
            reply.headers.push_back({"Access-Control-Allow-Headers", std::string{*wanted}});
         return reply;
      }
      if (req.method != "POST")
         return HttpReply::methodNotAllowed(req);
      if (req.body.size() > maxInviteBody)
         return inviteSays(HttpStatus::contentTooLarge, "That is too long.", *origin);
      std::span<const char> packed{req.body};
      if (!psio::validate_pssz<SignupInvitationRequest>(packed).ok())
         return inviteSays(HttpStatus::badRequest, notAnAskText, *origin);
      auto asked = psio::from_pssz<SignupInvitationRequest>(psio::trusted{packed});
      if (asked.handoff.size() != handoffSize || asked.temporaryKey[0] != 0x04)
         return inviteSays(HttpStatus::badRequest, notAnAskText, *origin);
      if (!config.open)
         return inviteSays(HttpStatus::serviceUnavailable, closedWords(), *origin);
      std::string why;
      auto        issuing = issuingNow(config, why);
      if (!issuing)
         return inviteSays(HttpStatus::serviceUnavailable, why, *origin);

      // SAFETY: THE HAND-OFF IS SPENT HERE, before the invite service is
      // asked and before anything is signed, in a step that is kept
      // whatever follows. A call that fails, an answer that is refused and
      // a second request all find it spent: one hand-off, one signature.
      auto       hash      = sha256(asked.handoff.data(), asked.handoff.size());
      auto       now       = wallNow();
      HttpStatus refusedAs = HttpStatus::ok;
      PSIBASE_SUBJECTIVE_TX
      {
         refusedAs  = HttpStatus::ok;
         auto table = XSignup{}.open<SignupHandoffTable>();
         auto row   = table.get(hash);
         if (!row)
            refusedAs = HttpStatus::notFound;
         else if (row->spent)
            refusedAs = HttpStatus::conflict;
         else if (row->expires <= now)
            refusedAs = HttpStatus::gone;
         else
         {
            row->spent = true;
            table.put(*row);
         }
         removeHandoffs(now);
      }
      if (refusedAs == HttpStatus::notFound)
         return inviteSays(refusedAs, handoffUnknownText, *origin);
      if (refusedAs == HttpStatus::conflict)
         return inviteSays(refusedAs, handoffSpentText, *origin);
      if (refusedAs == HttpStatus::gone)
         return inviteSays(refusedAs, handoffExpiredText, *origin);

      // SAFETY: THE CAMPAIGN AND THE ISSUER KEY SENT ARE THIS HOST'S OWN:
      // its operator's setting and its vault's key. Of the request only
      // the temporary key goes to the invite service.
      auto action =
          transactor<AsksInvite::StatementAsked>{XSignup::service, issuing->service}.hostStatement(
              issuing->campaign, issuing->key,
              std::vector<std::uint8_t>(asked.temporaryKey.begin(), asked.temporaryKey.end()));
      char first[256];
      auto size = callOrAbort(action.sender, action.service, action.method, action.rawData,
                              CallFlags::none, first);
      if (size > maxStatementAnswer)
         return inviteSays(HttpStatus::badGateway, serviceAnswerText, *origin);
      std::vector<char> answer(size);
      if (!answer.empty())
         std::memcpy(answer.data(), first, std::min(answer.size(), sizeof(first)));
      if (answer.size() > sizeof(first))
         raw::getResult(answer.data() + sizeof(first),
                        static_cast<std::int32_t>(answer.size() - sizeof(first)), sizeof(first));
      std::span<const char> returned{answer};
      if (!psio::validate_pssz<AsksInvite::HostStatement>(returned).ok())
         return inviteSays(HttpStatus::badGateway, serviceAnswerText, *origin);
      auto host = psio::from_pssz<AsksInvite::HostStatement>(psio::trusted{returned});
      auto answered = [&](const SignupInvitation& made)
      {
         return HttpReply{.contentType = "application/octet-stream",
                          .body        = psio::to_pssz(made),
                          .headers     = {{"Cache-Control", "no-store"},
                                          {"Access-Control-Allow-Origin", *origin},
                                          {"Vary", "Origin"}}};
      };
      if (host.refused != 0)
         return answered(SignupInvitation{.refused = host.refused});
      if (host.statement.empty())
         return inviteSays(HttpStatus::badGateway, serviceAnswerText, *origin);

      // SAFETY: WHAT THE ISSUER KEY SIGNS HERE is the digest the invite
      // service returned, as it returned it: no byte of the request, and
      // nothing this service computed. Nothing is signed for an answer
      // that says `refused`.
      std::string notSigned;
      auto        signature = NodeVault::sign(
          issuerKeyName,
          std::span<const char>{reinterpret_cast<const char*>(host.digest.data()),
                                host.digest.size()},
          notSigned);
      if (!signature || signature->size() != 64)
         return inviteSays(HttpStatus::serviceUnavailable, notSignedText, *origin);
      return answered(SignupInvitation{.statement = std::move(host.statement),
                                       .signature = std::move(*signature)});
   }

   HttpReply seeOther(std::string location)
   {
      return HttpReply{.status  = HttpStatus::seeOther,
                       .headers = {{"Location", std::move(location)},
                                   {"Cache-Control", "no-store"},
                                   {"Referrer-Policy", "no-referrer"}}};
   }

   // Where a ticket whose provider step is complete goes next: the hand-off.
   HttpReply toReady(std::string_view ticket)
   {
      return seeOther("/ready?ticket=" + std::string{ticket});
   }

   // Back to the first page, which says what went wrong.
   HttpReply toHow(std::string_view problem)
   {
      return seeOther("/?" + formEncode({{"provider_error", problem}}));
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
   HttpReply otherBrowser(const SignupAuthRequest&, std::string_view problem)
   {
      return toHow(problem);
   }

   // Gives a provider identity to a sign-up: the link is made, or kept as it
   // is with the handle of today. Nothing if the identity has an account
   // already.
   std::optional<SignupLink> linkTicket(std::string_view provider,
                                        std::string_view subject,
                                        std::string_view handle)
   {
      SignupLink link;
      bool       taken = false;
      PSIBASE_SUBJECTIVE_TX
      {
         auto table = XSignup{}.open<SignupLinkTable>();
         link       = table.get(std::tuple{std::string{provider}, std::string{subject}})
                    .value_or(SignupLink{.provider = std::string{provider},
                                         .subject  = std::string{subject},
                                         .created  = wallNow()});
         taken = link.account.has_value();
         if (!taken)
         {
            link.handle = std::string{handle};
            table.put(link);
         }
      }
      if (taken)
         return std::nullopt;
      return link;
   }

   // What a provider is called on the page: as /status names it.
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
      PSIO_REFLECT(BeginRequest, attr(provider, utf8))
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
      auto config = readConfig();
      if (!chainIsBooted() || !config.open)
         return ownError(HttpStatus::forbidden, closedText);
      if (!NodeVault::unlocked())
         return ownError(HttpStatus::serviceUnavailable, lockedText);
      std::string why;
      auto        issuing = issuingNow(config, why);
      if (!issuing)
         return ownError(HttpStatus::serviceUnavailable, why);
      if (limitReachedNow(*issuing))
         return ownError(HttpStatus::serviceUnavailable, limitReachedText);
      if (body.provider == devProvider)
      {
         if (!config.dev_provider)
            return ownError(HttpStatus::notFound, "Unknown sign-in provider.");
         // The development provider checks nothing, and answers at once.
         // Each sign-up through it is an identity of its own.
         auto id   = newTicketId();
         auto link = linkTicket(devProvider, id, "developer");
         check(link.has_value(), "a new ticket has no account");
         auto issued = issueTicket(link, id);
         auto reply  = ownJson(BeginReply{issued.row.ticket, std::nullopt});
         reply.headers.push_back(ticketCookie(issued.row, issued.secret));
         return reply;
      }

      auto provider = findProvider(config, body.provider);
      if (!provider)
         return ownError(HttpStatus::notFound, "Unknown sign-in provider.");
      auto  issued = issueTicket(std::nullopt);
      auto& ticket = issued.row;
      // The provider's answer is taken only from the browser that began
      // here: it is given a secret in a cookie, and the round trip keeps
      // the secret's hash. Without that, somebody could sign in at the
      // provider as themselves and have another person open the way back,
      // who would then sign up as the first one's identity.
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
         return endRoundTrip(toHow("timeout"), cookie);
      if (code.empty())
         return endRoundTrip(toHow("cancelled"), cookie);
      auto provider = findProvider(readConfig(), started.provider);
      if (started.expires <= wallNow() || !provider)
         return endRoundTrip(toHow("timeout"), cookie);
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
      }
      to<XHttp>().sendReply(pending.client, reply);
   }

   // The provider did not say who the visitor is: a round trip of a ticket
   // goes back to the first page. `timeout`: it could not be reached, or
   // was waited for long enough. `refused`: it answered, and not with what
   // was asked for (a client id or secret it does not know, a code it does
   // not take): no waiting would have changed that.
   void ticketFailed(const SignupPendingRequest& pending, std::string_view problem = "timeout")
   {
      redirectBrowser(pending, toHow(problem));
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
         return redirectBrowser(pending, toHow("timeout"));
      auto link = linkTicket(pending.provider, subject, handle);
      if (!link)
         return redirectBrowser(pending, toHow("has-account"));
      bindTicket(*ticket, *link);
      touchTicket(*ticket);
      redirectBrowser(pending, toReady(ticket->ticket));
   }

   struct TicketInfoRequest
   {
      std::string ticket;
      PSIO_REFLECT(TicketInfoRequest, attr(ticket, utf8))
   };

   struct TicketInfo
   {
      // "started", "verified" or "used"
      std::string state;
      // Who the provider said the visitor is, and what the provider is called
      std::string handle;
      std::string provider;
      PSIO_REFLECT(TicketInfo, attr(state, utf8), attr(handle, utf8), attr(provider, utf8))
   };

   // POST /ticket/info: where a sign-up stands. It says what the ticket's
   // holder gave or was told, and nothing else.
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

      TicketInfo info{.state = row->state == SignupTicket::started    ? "started"
                               : row->state == SignupTicket::verified ? "verified"
                                                                      : "used"};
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

   constexpr auto handoffTtl = std::chrono::minutes(10);

   HttpReply handOff(const HttpRequest&          req,
                     std::optional<std::int32_t> socket,
                     const SignupConfig&         config,
                     const SignupTicket&         row)
   {
      auto now = wallNow();
      if (row.state == SignupTicket::handedOff)
         return toHow("used");
      if (row.expires <= now)
      {
         auto reply = toHow("timeout");
         reply.headers.push_back(ticketCookie(row, {}));
         return reply;
      }
      if (row.provider.empty())
         return toHow("unknown");
      std::string why;
      auto        issuing = config.open ? issuingNow(config, why) : std::nullopt;
      if (!issuing)
         return toHow("closed");

      // SAFETY: THE HAND-OFF VALUE IS KEPT NOWHERE. It leaves in the
      // address below and only its hash is stored.
      char value[handoffSize];
      raw::getRandom(value, sizeof(value));
      SignupHandoff made{.hash     = sha256(value, sizeof(value)),
                         .provider = row.provider,
                         .subject  = row.subject,
                         .expires  = now + handoffTtl};
      std::string   refused;
      PSIBASE_SUBJECTIVE_TX
      {
         refused.clear();
         removeHandoffs(now);
         auto tickets = XSignup{}.open<SignupTicketTable>();
         auto links   = XSignup{}.open<SignupLinkTable>();
         auto counts  = XSignup{}.open<SignupHandoffCountTable>();
         // SAFETY: ONE TICKET, ONE HAND-OFF. The ticket is read again and
         // marked in the step that makes the hand-off and counts it: two
         // loads at once make one.
         auto ticket = tickets.get(row.ticket);
         if (!ticket)
         {
            refused = "timeout";
            continue;
         }
         if (ticket->state == SignupTicket::handedOff)
         {
            refused = "used";
            continue;
         }
         auto held = links.get(std::tuple{row.provider, row.subject});
         if (!held)
         {
            refused = "unknown";
            continue;
         }
         if (held->account)
         {
            refused = "has-account";
            continue;
         }
         auto count = counts.get({}).value_or(SignupHandoffCount{});
         if (count.window + issuing->allWindow <= now)
         {
            count.window    = now;
            count.in_window = 0;
         }
         if (held->window + issuing->identityWindow <= now)
         {
            held->window = now;
            held->made   = 0;
         }
         if (count.in_window >= issuing->maxInAll)
            refused = "limit-all";
         else if (held->made >= issuing->maxPerIdentity)
            refused = "limit-identity";
         if (!refused.empty())
            continue;
         ++count.in_window;
         counts.put(count);
         ++held->made;
         links.put(*held);
         ticket->state = SignupTicket::handedOff;
         tickets.put(*ticket);
         XSignup{}.open<SignupHandoffTable>().put(made);
      }
      if (!refused.empty())
         return toHow(refused);
      return seeOther(siblingOrigin(req, socket, AccountNumber{http_detail::dockHost}) + "/@" +
                      issuing->service.str() + "/i/new#host=" +
                      toBase64Url(std::string_view{value, sizeof(value)}));
   }

   std::optional<HttpReply> serveReady(const HttpRequest&          req,
                                       std::optional<std::int32_t> socket)
   {
      if (req.method != "GET")
         return HttpReply::methodNotAllowed(req);
      auto                        id = req.query<TicketInfoRequest>().ticket;
      std::optional<SignupTicket> row;
      if (validTicketId(id))
         row = readTicket(id);
      if (!row)
         return seeOther("/");
      if (!holderSecret(req, *row))
         return toHow("other-browser");
      return handOff(req, socket, readConfig(), *row);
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
      auto guest = sessionThatSpeaks(req).guest;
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

      // The key is one no service has stored. What checks its signature is
      // the code that the key type's checker account holds NOW, where the
      // account is a verifier of the chain (psibase/checker.hpp,
      // checkerHash): the hash is read from the chain's state while this
      // write is answered, and kept nowhere in this node's own data. The
      // node runs that code as it runs the code of a transaction's claim
      // (doc/consensus/claims-build.md, 3.5).
      const auto checker = checkerHash(*verifier);
      if (!checker)
         return fail(req, HttpStatus::badRequest,
                     "This chain holds no code that checks this kind of key.");
      // Aborts the request if the signature is not this key's over this
      // write: only the code's `true` is a yes. Its abort, no value and
      // every other value are a no.
      auto message = listMessage(locator, body.version, body.blob);
      check(checkerAccepts(*checker, sha256(message.data(), message.size()), body.key, body.sig),
            "the claim's code did not accept the proof");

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

   // ---------------------------------- the inviting account as partner

   struct PartnerRequest
   {
      AccountNumber           account;
      std::optional<KeyInput> owner;
      std::optional<KeyInput> active;
      PSIO_REFLECT(PartnerRequest, account, owner, active)
   };

   // The node's inviting account is the recovery partner of the accounts
   // whose auth-sig record names it. A guest holding a recovery grant for
   // an account (see serveStart and onUser) gets one transaction, signed by
   // it, that acts on the account.
   HttpReply servePartner(const HttpRequest& req, const SessionInfo& session, std::string_view what)
   {
      auto body   = psio::from_ijson<PartnerRequest>(req.body);
      auto config = readConfig();
      if (!inviterReady(config))
         return fail(req, HttpStatus::serviceUnavailable, "This node has no inviting account.");

      auto grant = grantOf(session.guest);
      if (!grant || grant->account != body.account)
         return fail(req, HttpStatus::forbidden,
                     "Sign in with the provider the account was invited with first.");

      auto record = recordOf(body.account);
      if (!record)
         return fail(req, HttpStatus::notFound, "No such account.");
      if (record->partner != config.inviter)
         return fail(req, HttpStatus::forbidden,
                     "This node's inviting account is not that account's recovery partner.");

      using AuthSig::AccountState;
      Action act{.sender = config.inviter, .service = AuthSig::AuthSig::service};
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

      // Not signed on a head that is old by this node's clock (VaultSign.hpp,
      // `tooOldToSignOn`): the transaction would expire `partnerSeconds`
      // after that head's time, the chain would refuse it, and the grant
      // would be spent for nothing. Said before anything is signed, and the
      // grant is left (gofractally/psibase#3562).
      if (auto old = VaultSign::tooOldToSignOn(to<Transact>().headBlock().time))
         return fail(req, HttpStatus::serviceUnavailable,
                     "Nothing was signed: " + *old + "; try again in a few seconds.");

      // Signed before the grant is spent: a vault that signs nothing now
      // leaves the grant for when it does.
      std::string why;
      auto        trx = VaultSign::transaction(inviterKeyName, std::vector<Action>{std::move(act)},
                                               partnerSeconds, why);
      if (!trx)
         return fail(req, HttpStatus::serviceUnavailable, vaultWords(why));
      // One transaction per grant.
      PSIBASE_SUBJECTIVE_TX
      {
         XSignup{}.open<SignupRecoveryGrantTable>().erase(session.guest);
      }
      return json(req, TransactionReply{psio::to_pssz(*trx), partnerSeconds});
   }

   // --------------------------------------------------------------- admin

   struct InviterInfo
   {
      AccountNumber account;
      // The public key this node signs as the account with: its key
      // `x-signup.inviter` in the node's vault. Empty while the vault gives
      // none; `unavailable` then says why, in words.
      std::string                key;
      std::optional<std::string> unavailable;
      // Whether the account exists on chain, and the active key it has
      // there (left out for an account that is not on auth-sig)
      bool                       exists = false;
      std::optional<std::string> account_key;
      // The account exists and its key is this node's
      bool ready = false;
      PSIO_REFLECT(InviterInfo,
                   account,
                   attr(key, utf8),
                   attr(unavailable, utf8),
                   exists,
                   attr(account_key, utf8),
                   ready)
   };

   // A configuration as an administrator writes it: what is left out has
   // its default.
   struct ConfigInput
   {
      std::optional<bool>                        open;
      std::optional<AccountNumber>               inviter;
      std::optional<bool>                        dev_provider;
      std::optional<std::vector<SignupProvider>> providers;
      std::optional<AccountNumber>               invite_service;
      std::optional<AccountNumber>               campaign;
      std::optional<std::uint32_t>               max_per_identity;
      std::optional<std::uint32_t>               identity_window_seconds;
      std::optional<std::uint32_t>               max_in_all;
      std::optional<std::uint32_t>               all_window_seconds;
      PSIO_REFLECT(ConfigInput,
                   open,
                   inviter,
                   dev_provider,
                   providers,
                   invite_service,
                   campaign,
                   max_per_identity,
                   identity_window_seconds,
                   max_in_all,
                   all_window_seconds)
   };

   // WHAT IS WRONG WITH THE FORM OF A CONFIGURATION THAT WAS SENT, in words
   // for the operator who sent it: the first member that has not the form
   // it takes, by its name. Nothing if every member this service knows has
   // its form (a member it does not know is not looked at: it is dropped).
   //
   // SAFETY: NOTHING THAT WAS SENT IS SAID BACK but an `inviter`, an
   // `invite_service` or a `campaign` that is no account name, which is a
   // name somebody typed: a configuration may carry what its sender took
   // for a secret.
   constexpr std::string_view configShape =
       "A sign-up configuration is {`open`: true or false, `inviter`: an account name, "
       "`dev_provider`: true or false, `providers`: a list of {`name`, `client_id`, ...}, "
       "`invite_service`: an account name, `campaign`: an account name, `max_per_identity`, "
       "`identity_window_seconds`, `max_in_all` and `all_window_seconds`: whole numbers}; any "
       "member may be left out.";

   std::optional<std::string> configFault(std::span<const char> body)
   {
      psio::json_value json;
      if (!psio::decode_json_checked(psio::ijson{}, body, json).ok() || !json.as_object())
         return "That is not a sign-up configuration. " + std::string{configShape};
      // A member that is left out, or null, has its default
      auto given = [&](std::string_view name) -> const psio::json_value*
      {
         const auto* value = json.find(name);
         if (!value || (!value->as_string() && !value->as_bool() && !value->as_number() &&
                        !value->as_array() && !value->as_object()))
            return nullptr;
         return value;
      };
      auto whole = [](const psio::json_value& value)
      {
         const auto* number = value.as_number();
         auto        n      = number ? number->as_uint64() : std::nullopt;
         return n && *n <= std::numeric_limits<std::uint32_t>::max();
      };
      for (std::string_view name : {"open", "dev_provider"})
         if (const auto* value = given(name); value && !value->as_bool())
            return "`" + std::string{name} + "` is true or false.";
      for (std::string_view name : {"inviter", "invite_service", "campaign"})
         if (const auto* value = given(name))
         {
            const auto* text = value->as_string();
            if (!text)
               return "`" + std::string{name} + "` is the name of an account, as text.";
            if (text->empty() || text->starts_with('#') || !isAccountNumberText(*text))
            {
               bool plain = text->size() <= 32 &&
                            std::ranges::all_of(*text, [](unsigned char c) { return c >= 0x20 && c < 0x7f && c != '"' && c != '\\'; });
               return "`" + std::string{name} +
                      "`: " + (plain ? "\"" + *text + "\" is" : std::string{"that is"}) +
                      " not an account name (lower-case letters, digits and hyphens, at most 24 "
                      "characters, with an optional numbered subaccount).";
            }
         }
      for (std::string_view name : {"max_per_identity", "identity_window_seconds", "max_in_all",
                                    "all_window_seconds"})
         if (const auto* value = given(name); value && !whole(*value))
            return "`" + std::string{name} + "` is a whole number, 1 or more.";
      if (const auto* value = given("providers"))
      {
         const auto* list = value->as_array();
         if (!list)
            return "`providers` is a list of {`name`, `client_id`, ...}.";
         std::size_t at = 0;
         for (const auto& provider : *list)
         {
            ++at;
            auto which = "`providers`, entry " + std::to_string(at) + ": ";
            if (!provider.as_object())
               return which + "it is {`name`, `client_id`, ...}.";
            const auto* name = provider.find("name");
            if (!name || !name->as_string() || name->as_string()->empty())
               return which + "`name` is the provider's name, as text (such as \"github\").";
            for (std::string_view member :
                 {"label", "client_id", "authorize_url", "token_url", "user_url", "scope",
                  "id_field", "handle_field", "token_auth"})
               if (const auto* text = provider.find(member);
                   text && (text->as_bool() || text->as_number() || text->as_array() ||
                            text->as_object()))
                  return which + "`" + std::string{member} + "` is text.";
         }
      }
      return {};
   }

   // The configuration `input` asks for, or, in `why`, what is wrong with it.
   std::optional<SignupConfig> configOf(ConfigInput input, std::string& why)
   {
      SignupConfig config;
      config.open                    = input.open.value_or(config.open);
      config.inviter                 = input.inviter.value_or(config.inviter);
      config.dev_provider            = input.dev_provider.value_or(config.dev_provider);
      config.providers               = input.providers.value_or(config.providers);
      config.invite_service          = input.invite_service;
      config.campaign                = input.campaign;
      config.max_per_identity        = input.max_per_identity;
      config.identity_window_seconds = input.identity_window_seconds;
      config.max_in_all              = input.max_in_all;
      config.all_window_seconds      = input.all_window_seconds;
      if (config.inviter == AccountNumber{})
         why = "`inviter` is the name of an account.";
      else if (config.invite_service && *config.invite_service == AccountNumber{})
         why = "`invite_service` is the name of an account.";
      else if (config.campaign && *config.campaign == AccountNumber{})
         why = "`campaign` is the name of an account.";
      else if (config.max_per_identity.has_value() != config.identity_window_seconds.has_value())
         why = "`max_per_identity` and `identity_window_seconds` are set together: the most "
               "invitations one sign-in is given, and the seconds that is counted over.";
      else if (config.max_in_all.has_value() != config.all_window_seconds.has_value())
         why = "`max_in_all` and `all_window_seconds` are set together: the most invitations "
               "given in all, and the seconds that is counted over.";
      else if (config.max_per_identity && *config.max_per_identity == 0)
         why = "`max_per_identity` is 1 or more.";
      else if (config.identity_window_seconds && *config.identity_window_seconds == 0)
         why = "`identity_window_seconds` is 1 or more.";
      else if (config.max_in_all && *config.max_in_all == 0)
         why = "`max_in_all` is 1 or more.";
      else if (config.all_window_seconds && *config.all_window_seconds == 0)
         why = "`all_window_seconds` is 1 or more.";
      if (!why.empty())
         return std::nullopt;
      return config;
   }

   // GET /secrets: for each provider of the configuration, the name its
   // client secret has in the node's vault and whether it can be read now,
   // which is all that is ever said of one. A secret is set and removed at
   // the admin page's Service secrets (x-admin's /vault/set-secret, with a
   // touch of the passkey), under `label`; this service only reads it.
   struct ProviderSecretState
   {
      std::string name;
      std::string label;
      bool        secret_set = false;
      PSIO_REFLECT(ProviderSecretState, attr(name, utf8), attr(label, utf8), secret_set)
   };
   struct SecretsView
   {
      std::vector<ProviderSecretState> secrets;
      bool                             vault_unlocked = false;
      PSIO_REFLECT(SecretsView, secrets, vault_unlocked)
   };

   struct IssuerInfo
   {
      bool                         ready = false;
      std::string                  why;
      std::optional<AccountNumber> invite_service;
      std::optional<AccountNumber> campaign;
      std::vector<char>            key;
      PSIO_REFLECT(IssuerInfo, ready, attr(why, utf8), invite_service, campaign, key)
   };

   std::optional<HttpReply> serveAdmin(const HttpRequest& req, std::optional<std::int32_t> socket)
   {
      auto target = req.path();
      if (target != "/config" && target != "/secrets" && target != "/inviter" &&
          target != "/inviter/accept" && target != "/issuer")
         return std::nullopt;
      // Before the check: see adminPreflight
      if (req.method == "OPTIONS")
         return adminPreflight(req, "GET, PUT, POST, OPTIONS");
      if (auto denied = to<XAdmin>().checkAuth(req, socket))
         return denied;
      auto headers = adminCors(req);

      // THE INVITING ACCOUNT ACCEPTS THE NETWORK'S TOKEN. Nothing lands in
      // a balance before its account has accepted the token: an act of the
      // account itself, which only this node can sign for (its key is
      // here). The operator asks for it once, when the account exists and
      // has fuel. Payments to it land from then on.
      if (target == "/inviter/accept")
      {
         if (req.method != "POST")
            return HttpReply::methodNotAllowed(req);
         auto refused = [&](std::string_view why)
         {
            auto reply    = failNoCors(HttpStatus::serviceUnavailable, why);
            reply.headers = std::move(headers);
            return reply;
         };
         auto config = readConfig();
         if (!chainIsBooted() || !inviterReady(config))
            return refused("The inviting account does not exist on chain with this node's key yet.");
         std::string why;
         auto        token = tokenToAccept(why);
         if (!token)
            return refused(why);
         if (!submitAsInviter(
                 {actionAs(config.inviter, Tokens::service, "accept",
                           psio::to_pssz(std::tuple{*token})),
                  actionAs(config.inviter, Tokens::service, "setState",
                           psio::to_pssz(std::tuple{*token, std::uint8_t{Tokens::State::accept}}))},
                 why))
            return refused(vaultWords(why));
         return HttpReply{.headers = std::move(headers)};
      }

      if (target == "/secrets")
      {
         if (req.method != "GET")
            return HttpReply::methodNotAllowed(req);
         SecretsView view{.vault_unlocked = NodeVault::unlocked()};
         for (const auto& p : readConfig().providers)
         {
            std::string why;
            view.secrets.push_back({p.name, XSignup::service.str() + "." + p.name,
                                    providerSecret(p.name, why).has_value()});
         }
         HttpReply reply{.contentType = "application/json", .headers = std::move(headers)};
         psio::to_ijson(view, reply.body);
         return reply;
      }

      if (target == "/issuer")
      {
         if (req.method != "GET")
            return HttpReply::methodNotAllowed(req);
         auto        config = readConfig();
         IssuerInfo  info{.invite_service = config.invite_service, .campaign = config.campaign};
         std::string noKey;
         if (auto point = issuerPoint(noKey))
            info.key.assign(point->begin(), point->end());
         if (!chainIsBooted())
            info.why = "This node is not connected to a network yet.";
         else
            info.ready = issuingNow(config, info.why).has_value();
         HttpReply reply{.contentType = "application/json", .headers = std::move(headers)};
         psio::to_ijson(info, reply.body);
         return reply;
      }

      if (target == "/inviter")
      {
         if (req.method != "GET")
            return HttpReply::methodNotAllowed(req);
         auto        config = readConfig();
         std::string keyWhy;
         auto        key = inviterKey(keyWhy);
         InviterInfo info{.account = config.inviter,
                          .key     = key ? AuthSig::SubjectPublicKeyInfoText::text(*key) : "",
                          .ready   = chainIsBooted() && inviterReady(config)};
         if (!key)
            info.unavailable = vaultWords(keyWhy);
         if (chainIsBooted())
         {
            info.exists = to<Accounts>().getAccount(config.inviter).has_value();
            if (auto record = recordOf(config.inviter))
               info.account_key = AuthSig::SubjectPublicKeyInfoText::text(record->active.key);
         }
         HttpReply   reply{.contentType = "application/json", .headers = std::move(headers)};
         psio::to_ijson(info, reply.body);
         return reply;
      }

      if (req.method == "PUT")
      {
         if (req.contentType != "application/json")
            return failNoCors(HttpStatus::unsupportedMediaType,
                              "Content-Type must be application/json");
         ConfigInput input;
         // The member that has not its form is named (configFault); a body
         // that still does not decode is told the whole shape.
         auto fault = configFault(std::span<const char>{req.body});
         if (!fault &&
             !psio::decode_json_checked(psio::ijson{}, std::span<const char>{req.body}, input).ok())
            fault = "That is not a sign-up configuration. " + std::string{configShape};
         if (fault)
         {
            auto reply    = failNoCors(HttpStatus::badRequest, *fault);
            reply.headers = std::move(headers);
            return reply;
         }
         std::string why;
         auto        parsed = configOf(std::move(input), why);
         if (!parsed)
         {
            auto reply    = failNoCors(HttpStatus::badRequest, why);
            reply.headers = std::move(headers);
            return reply;
         }
         auto config = std::move(*parsed);
         auto now    = wallNow();
         // SAFETY: NO HAND-OFF OUTLIVES THE SETTINGS IT WAS MADE UNDER. One
         // made for another invite service or campaign is removed with the
         // change, in the same step, and is redeemed by nobody.
         PSIBASE_SUBJECTIVE_TX
         {
            auto table  = XSignup{}.open<SignupConfigTable>();
            auto stored = table.get({}).value_or(SignupConfig{});
            removeHandoffs(now, stored.invite_service != config.invite_service ||
                                    stored.campaign != config.campaign);
            table.put(config);
         }
         return HttpReply{.headers = std::move(headers)};
      }
      if (req.method != "GET")
         return HttpReply::methodNotAllowed(req);
      // The configuration, and with it THE CALLBACK ADDRESS a sign-in
      // provider is to be given (what an operator registers there): the
      // address this service sends the provider when a sign-in starts
      // (beginRoundTrip's `redirect_uri`), built the same way, so that the
      // admin page shows it and does not build one of its own. It is said,
      // not set: a configuration that carries the member back is taken and
      // the member is not read (ConfigInput has none).
      auto json = psio::from_ijson<psio::json_value>(psio::to_ijson(readConfig()));
      json.set("oauth_callback", siblingOrigin(req, socket, XSignup::service) + "/oauth/callback");
      HttpReply reply{.contentType = "application/json", .headers = std::move(headers)};
      psio::to_ijson(json, reply.body);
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

   // A NODE WITH NO CHAIN HAS NOTHING TO SIGN UP TO. What is not the
   // admin's (above) is answered as every address of such a node that has
   // no service of the node's own behind it is answered (x-http, where it
   // finds no chain): a page is sent to the admin page, anything else is
   // told that the node is not connected to a network.
   if (!chainIsBooted())
   {
      if (request.method == "GET" || request.method == "HEAD")
         return redirectTo(siblingOrigin(request, socket, XAdmin::service) + "/");
      constexpr std::string_view words =
          "<html><body>Node is not connected to any psibase network.</body></html>";
      return HttpReply{.status      = HttpStatus::serviceUnavailable,
                       .contentType = "text/html",
                       .body        = std::vector(words.begin(), words.end())};
   }

   auto target = request.path();
   if (target == "/ready")
      return serveReady(request, socket);
   // This host's own page, and what it asks before there is any session
   if (auto page = servePage(request, target))
      return page;
   if (request.method != "OPTIONS" && target == "/begin")
      return serveBegin(request, socket);
   if (request.method != "OPTIONS" && target == "/ticket/info")
      return serveTicketInfo(request);
   if (target == "/invite")
      return serveInvite(request);
   if (request.method == "OPTIONS")
      return HttpReply{.headers = cors(request)};

   if (target == "/oauth/callback")
   {
      if (request.method != "GET")
         return HttpReply::methodNotAllowed(request);
      return serveCallback(request, socket);
   }

   if (target.starts_with("/list/"))
      return serveList(request, std::string_view{target}.substr(6));

   // Everything else is the sign-in page acting for a guest: for one who
   // speaks (sessionThatSpeaks).
   auto session = sessionThatSpeaks(request);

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

   if (target == "/oauth/start" || target == "/oauth/finish" || target.starts_with("/partner/"))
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
   // (It answered: whatever it said that is no token is its refusal.)
   if ((!provider || !token) && pending.ticket)
      return ticketFailed(pending, "refused");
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
      return ticketFailed(pending, "refused");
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
      // passkey): it only has to be the one whose record names the account.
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
   // A sign-in is for a ticket or for a recovery: there is no third.
   replyToBrowser(pending, failNoCors(HttpStatus::badRequest, "Unknown purpose."));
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

PSIBASE_DISPATCH(XSignup)
