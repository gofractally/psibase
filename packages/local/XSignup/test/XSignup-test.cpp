// x-signup: the invite a new person enters by (gofractally/psibase#2532),
// the encrypted account lists, the service's own pages, the providers'
// secrets, the configuration, and the node's inviting account acting as
// recovery partner.
//
// TWO CHAINS. Most cases run on the chain every test shares: it has no
// invite service and bills in no token, so a request for an invite is
// answered "not inviting" where the node's inviting account is not there,
// and "no invites to give" where it is. The cases that follow a sign-up as
// far as the account boot a chain of their own (`Fixture f{true}`): the
// default packages and the invite service's (InviteService), with a token
// MADE BY THE FIXTURE. The base system has no token of its own: the
// producer issues one with the token service's own actions, the billing
// service is told to bill in it, and billing is switched on, as a
// network's boot does at its end. Neither chain has a favor service: this
// tree has none, and x-signup asks for none.
//
// The last case holds x-signup's own statement of the invite service
// (XSignupAsksInvite.hpp) to the invite service's headers.
#include <services/local/XSignup.hpp>

#include <algorithm>
#include <catch2/catch_test_macros.hpp>
#include <map>
#include <memory>
#include <psio/json_value.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/storedCode.hpp>
#include <psibase/testerApi.hpp>
#include <psibase/verifier.hpp>
#include <services/local/XAdmin.hpp>
#include <services/local/XSignupAsksInvite.hpp>
#include <services/local/XTimer.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthNone.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/Credentials.hpp>
#include <services/system/PrivateKeyInfo.hpp>
#include <services/system/SetCode.hpp>
#include <services/system/Spki.hpp>
#include <services/system/VirtualServer.hpp>
#include <services/user/Invite.hpp>
#include <services/user/InviteTables.hpp>
#include <services/user/Tokens.hpp>
#include <services/user/tokenTypes.hpp>
#include <string>
#include <tuple>
#include <vector>
#include "Guest.hpp"

using namespace psibase;
using namespace LocalService;
using namespace SystemService;
using AuthSig::AccountState;
using AuthSig::KeySpec;
using AuthSig::PrivateKeyInfo;
using AuthSig::SubjectPublicKeyInfo;
using TestGuest::Guest;
using UserService::Quantity;
using UserService::Tokens;
using UserService::TokensAddress;
using UserService::InviteNs::GiftState;
using UserService::InviteNs::Invite;

namespace
{
   // The account that invites, and the tester's producer, which issues the
   // token of a chain that has one and holds its treasury
   const auto inviter  = AccountNumber{"signupsvc"};
   const auto producer = AccountNumber{"firstprod"};
   // One of the fixture's token, in its smallest unit (4 decimal places)
   constexpr std::uint64_t psi = 10000;
   // What the fixture's token is made with, as a network's boot makes its
   // own: at most 1,000,000,000 ever (the most that may be issued is the
   // budget the price of storage is reckoned from), half of it the
   // producer's treasury, and fuel for the accounts that act once billing
   // is on.
   constexpr std::uint64_t maxIssued    = 1'000'000'000 * psi;
   constexpr std::uint64_t treasury     = maxIssued / 2;
   constexpr std::uint64_t producerFuel = 100'000 * psi;
   constexpr std::uint64_t accountsFuel = 100'000 * psi;
   constexpr std::uint64_t billingFuel  = 10 * psi;

   struct Key
   {
      PrivateKeyInfo       priv = PrivateKeyInfo::create();
      SubjectPublicKeyInfo pub  = getSubjectPublicKeyInfo(priv);
      KeyPair              pair() const { return {pub, priv}; }
      std::vector<char>    bytes() const { return {pub.data.begin(), pub.data.end()}; }
   };

   // Request and reply shapes, as a browser writes and reads them
   struct KeyInput
   {
      std::vector<char> key;
      std::uint64_t     seq;
      PSIO_REFLECT(KeyInput, key, seq)
   };
   struct IssuedTransaction
   {
      std::vector<char> transaction;
      std::uint32_t     valid_seconds;
      PSIO_REFLECT(IssuedTransaction, transaction, valid_seconds)
   };
   struct StartRequest
   {
      std::string                  provider;
      std::string                  browser;
      std::string                  resume;
      std::optional<std::string>   purpose;
      std::optional<AccountNumber> account;
      PSIO_REFLECT(StartRequest, provider, browser, resume, purpose, account)
   };
   struct RecoveryInfo
   {
      AccountNumber account;
      std::uint32_t valid_seconds;
      PSIO_REFLECT(RecoveryInfo, account, valid_seconds)
   };
   struct StartReply
   {
      std::string                 url;
      std::optional<RecoveryInfo> recovery;
      PSIO_REFLECT(StartReply, url, recovery)
   };
   struct ProviderInfo
   {
      std::string name;
      std::string label;
      PSIO_REFLECT(ProviderInfo, name, label)
   };
   struct Status
   {
      bool                        open;
      std::vector<ProviderInfo>   providers;
      std::string                 guest;
      std::optional<RecoveryInfo> recovery;
      AccountNumber               inviter;
      std::string                 host;
      std::string                 gift;
      std::string                 fuel;
      std::string                 unit;
      PSIO_REFLECT(Status, open, providers, guest, recovery, inviter, host, gift, fuel, unit)
   };
   struct InviterInfo
   {
      AccountNumber account;
      std::string   key;
      bool          ready;
      std::uint32_t made_today;
      std::uint64_t made_total;
      std::uint32_t unfinished;
      PSIO_REFLECT(InviterInfo, account, key, ready, made_today, made_total, unfinished)
   };
   // The configuration as GET /config gives it
   struct ConfigView
   {
      bool                         open;
      AccountNumber                inviter;
      std::string                  gift;
      std::optional<std::string>   fuel;
      std::uint32_t                max_per_day;
      std::optional<std::uint32_t> max_total;
      bool                         dev_provider;
      PSIO_REFLECT(ConfigView, open, inviter, gift, fuel, max_per_day, max_total, dev_provider)
   };
   struct ListReply
   {
      std::vector<char> blob;
      std::uint64_t     version;
      PSIO_REFLECT(ListReply, blob, version)
   };
   struct ListWrite
   {
      std::vector<char> blob;
      std::vector<char> key;
      std::uint64_t     version;
      std::vector<char> sig;
      PSIO_REFLECT(ListWrite, blob, key, version, sig)
   };
   struct PartnerRequest
   {
      AccountNumber           account;
      std::optional<KeyInput> owner;
      std::optional<KeyInput> active;
      PSIO_REFLECT(PartnerRequest, account, owner, active)
   };
   struct ErrorBody
   {
      std::string                error;
      std::optional<std::string> code;
      PSIO_REFLECT(ErrorBody, error, code)
   };
   struct NameReply
   {
      bool        ok;
      std::string problem;
      bool        taken;
      PSIO_REFLECT(NameReply, ok, problem, taken)
   };
   struct BeginReply
   {
      std::string                ticket;
      std::optional<std::string> url;
      PSIO_REFLECT(BeginReply, ticket, url)
   };
   struct TicketInfo
   {
      std::string state;
      std::string handle;
      std::string provider;
      PSIO_REFLECT(TicketInfo, state, handle, provider)
   };
   // What /invite answers when the invite exists
   struct Invited
   {
      std::uint32_t id;
      std::string   address;
      PSIO_REFLECT(Invited, id, address)
   };
   // The service's own pages
   const std::string ownOrigin = "https://x-signup.psibase.io";

   // A body that is already JSON text
   struct RawJson
   {
      std::string       text;
      std::string       contentType() const { return "application/json"; }
      std::vector<char> body() const { return {text.begin(), text.end()}; }
   };

   std::string hex(std::span<const char> bytes)
   {
      std::string result;
      for (unsigned char b : bytes)
      {
         result += "0123456789abcdef"[b >> 4];
         result += "0123456789abcdef"[b & 15];
      }
      return result;
   }

   std::string headerOf(const HttpReply& reply, std::string_view name)
   {
      for (auto& h : reply.headers)
         if (h.matches(name))
            return h.value;
      return {};
   }

   // Every cookie a reply sets, as it sets it
   std::vector<std::string> cookiesOf(const HttpReply& reply)
   {
      std::vector<std::string> result;
      for (auto& h : reply.headers)
         if (h.matches("set-cookie"))
            result.push_back(h.value);
      return result;
   }

   std::string textOf(const HttpReply& reply)
   {
      return std::string(reply.body.begin(), reply.body.end());
   }

   // The words and the code of an answer that is an error
   ErrorBody saidBy(const HttpReply& reply)
   {
      UNSCOPED_INFO(textOf(reply));
      REQUIRE(reply.contentType == "application/json");
      REQUIRE(reply.status != HttpStatus::ok);
      return psio::from_ijson<ErrorBody>(textOf(reply));
   }
   std::string codeOf(const HttpReply& reply)
   {
      return saidBy(reply).code.value_or("");
   }
   std::string errorOf(const HttpReply& reply)
   {
      if (reply.contentType != "application/json" || reply.status == HttpStatus::ok)
         return textOf(reply);
      return psio::from_ijson<ErrorBody>(textOf(reply)).error;
   }

   // What these tests read of an account
   struct PriorExpiry
   {
      TimePointSec expires;
      PSIO_REFLECT(PriorExpiry, expires)
   };
   // (a key's bytes and its number: all these tests read of a key. The
   // query has no `verifier` to ask: a key is stored with the id of its
   // checker's code, which nothing here looks at.)
   struct KeyView
   {
      SubjectPublicKeyInfo key;
      std::uint64_t        seq = 0;
      PSIO_REFLECT(KeyView, key, seq)
   };
   struct AccountView
   {
      KeyView                      owner;
      KeyView                      active;
      std::optional<AccountNumber> partner;
      AccountState                 state;
      std::vector<PriorExpiry>     priorOwners;
      PSIO_REFLECT(AccountView, owner, active, partner, state, priorOwners)
   };
   struct AccountData
   {
      std::optional<AccountView> account;
      PSIO_REFLECT(AccountData, account)
   };
   struct AccountReply
   {
      AccountData data;
      PSIO_REFLECT(AccountReply, data)
   };

   // A chain with an invite service: the default packages (the token
   // service is among them, and Explorer, which names the billing service's
   // package: its account `vserver` is the one `transact` names as the
   // service that bills) and InviteService.
   std::vector<std::string> fundedPackages()
   {
      auto packages = DefaultTestChain::defaultPackages();
      packages.push_back("InviteService");
      return packages;
   }

   // A chain with an invite service and NO BILLING SERVICE: the same less
   // Explorer. No package of it names a billing service's, the account
   // `vserver` holds no code, and `transact` names nobody.
   std::vector<std::string> unbilledPackages()
   {
      auto packages = DefaultTestChain::defaultPackages();
      std::erase(packages, std::string{"Explorer"});
      packages.push_back("InviteService");
      return packages;
   }

   // `funded`: a network with an invite service that bills in a token, with
   // an inviting account that exists with the node's key, has accepted the
   // token and holds some. Without it (the chain every test shares) nothing
   // bills and there is no invite service, so no invite can be made: what
   // is asked before an invite is the same.
   //
   // `inviterPaid` (of a funded network): whether the inviting account was
   // paid. Without it the account is there with the node's key and holds
   // nothing: no fuel, no acceptance of the token, no balance.
   //
   // `Unbilled`: a network with an invite service where NOBODY BILLS
   // (`transact` names the null account), with an inviting account that
   // exists with the node's key and holds nothing, as it needs nothing
   // there. `codeThere`: the billing service's package is installed all
   // the same and `transact` was then told that nobody bills, so its
   // account holds code and bills nobody; without it the chain has no
   // billing service at all, and an action sent to its account would fail.
   struct Fixture
   {
      std::unique_ptr<DefaultTestChain> chain;
      DefaultTestChain&                 t;
      int                               sent  = 0;
      std::uint32_t                     token = 0;

      struct Unbilled
      {
         bool codeThere = false;
      };
      explicit Fixture(Unbilled unbilled)
          : chain(std::make_unique<DefaultTestChain>(unbilled.codeThere ? fundedPackages()
                                                                        : unbilledPackages())),
            t(*chain)
      {
         nextBlock();
         if (unbilled.codeThere)
            REQUIRE(t.from(Transact::service)
                        .to<Transact>()
                        .setBillingService(AccountNumber{})
                        .succeeded());
         REQUIRE(t.kvGet<CodeRow>(CodeRow::db, codeKey(VirtualServer::service)).has_value() ==
                 unbilled.codeThere);
         REQUIRE(t.from(producer).to<Transact>().getBillingService().returnVal() ==
                 AccountNumber{});
         // A node that invites, with the development provider. It names no
         // gift and no fuel.
         configure(R"("open":true,"dev_provider":true)");
         auto info = t.http(XSignup::service).get<InviterInfo>("/inviter");
         REQUIRE(info.account == inviter);
         REQUIRE(!info.ready);
         // What an operator does here: the account, with the key the node
         // signs as it with. Nothing more: there is no fuel to give it and
         // no token for it to accept.
         SubjectPublicKeyInfo key{AuthSig::parseSubjectPublicKeyInfo(info.key)};
         REQUIRE(t.from(producer)
                     .to<AuthSig::AuthSig>()
                     .newAccount(inviter, KeySpec::of(key), KeySpec::of(key), std::nullopt)
                     .succeeded());
         REQUIRE(t.http(XSignup::service).get<InviterInfo>("/inviter").ready);
      }

      explicit Fixture(bool funded = false, bool inviterPaid = true)
          : chain(funded ? std::make_unique<DefaultTestChain>(fundedPackages())
                         : std::make_unique<DefaultTestChain>()),
            t(*chain)
      {
         // The service signs from the head block's time: the chain's time
         // is the tester's own, nowhere near the wall clock.
         nextBlock();
         if (funded)
            startBilling();
         // A node that invites, with the development provider
         configure(R"("open":true,"dev_provider":true)");
         auto info = t.http(XSignup::service).get<InviterInfo>("/inviter");
         REQUIRE(info.account == inviter);
         REQUIRE(!info.ready);
         if (!funded)
            return;
         // What an operator does: the account, with the key the node signs
         // as it with; fuel; its acceptance of the token, which the node
         // signs; tokens.
         SubjectPublicKeyInfo key{AuthSig::parseSubjectPublicKeyInfo(info.key)};
         REQUIRE(t.from(producer)
                     .to<AuthSig::AuthSig>()
                     .newAccount(inviter, KeySpec::of(key), KeySpec::of(key), std::nullopt)
                     .succeeded());
         REQUIRE(t.http(XSignup::service).get<InviterInfo>("/inviter").ready);
         if (inviterPaid)
            payInviter();
      }

      // THE CHAIN'S TOKEN IS MADE HERE: the base system has none of its
      // own. The producer issues it with the token service's own actions;
      // `vserver` names it as the token resources are billed in; the
      // accounts that act once billing is on are given fuel; and billing is
      // switched on. What a network's boot does at its end.
      void startBilling()
      {
         auto tokens = t.from(producer).to<Tokens>();
         token       = tokens.create(UserService::Precision{4}, Quantity{maxIssued}).returnVal();
         REQUIRE(tokens
                     .mint(token, Quantity{treasury + producerFuel + accountsFuel + billingFuel},
                           psibase::Memo{""})
                     .succeeded());
         // Billing takes only a token whose issuer has given up, for good,
         // taking from any address, freezing and cancelling.
         REQUIRE(tokens
                     .setTokenConf(token, Tokens::TokenSettings::unrecallable |
                                              Tokens::TokenSettings::unfreezable |
                                              Tokens::TokenSettings::uncancellable)
                     .succeeded());
         REQUIRE(t.from(VirtualServer::service)
                     .to<VirtualServer>()
                     .init_billing(producer, token)
                     .succeeded());
         // Fuel: the producer, to which this fixture's transactions are
         // billed; `accounts`, as which a new account's name is approved;
         // and `vserver`, which alone may switch billing on.
         pay(VirtualServer::fuelAddress(producer), producerFuel);
         pay(VirtualServer::fuelAddress(SystemService::Accounts::service), accountsFuel);
         pay(VirtualServer::fuelAddress(VirtualServer::service), billingFuel);
         // (The producer's action comes first: both senders have fuel,
         // whichever of them the transaction that switches billing on is
         // billed to.)
         {
            nextBlock();
            auto trace = t.pushTransaction(t.makeTransaction(
                {transactor<VirtualServer>{producer, VirtualServer::service}.is_billing_enabled(),
                 transactor<VirtualServer>{VirtualServer::service, VirtualServer::service}
                     .enable_billing()}));
            INFO(trace.error.value_or(""));
            REQUIRE(!trace.error);
         }
         REQUIRE(t.from(producer).to<VirtualServer>().is_billing_enabled().returnVal());
         REQUIRE(t.from(producer).to<VirtualServer>().get_billing_token().returnVal() ==
                 std::optional<std::uint32_t>{token});
      }

      // What the operator pays the inviting account: fuel; then its
      // acceptance of the token, which the node signs; then tokens to give.
      void payInviter()
      {
         pay(VirtualServer::fuelAddress(inviter), 1000 * psi);
         REQUIRE(t.http(XSignup::service)
                     .post<HttpReply>("/inviter/accept", RawJson{"{}"})
                     .status == HttpStatus::ok);
         settle();
         pay(TokensAddress::own(inviter), 100000 * psi);
      }

      // What the fixture's token is called: its issuer has given it no
      // name, so it is `issuer.#number`. Written out here, not worked out
      // by the rule under test. What a page shows for it.
      std::string tokenLabel()
      {
         auto named = t.from(producer).to<Tokens>().getName(token).returnVal();
         REQUIRE(!named.has_value());
         return "firstprod.#" + std::to_string(token);
      }

      // Starts a block, a second after the last. The service dates the
      // transactions it issues from the time of the head block, not from
      // the wall clock, and they are valid for eight seconds after it
      // (gofractally/psibase#2512): the block that takes one must be the
      // next few, so a block is started only for a transaction.
      void nextBlock() { t.startBlock(); }

      // The producer pays out of the treasury.
      void pay(TokensAddress to, std::uint64_t amount)
      {
         nextBlock();
         auto trace = t.from(producer)
                          .to<Tokens>()
                          .transfer(token, TokensAddress::own(producer), std::move(to),
                                    Quantity{amount}, psibase::Memo{""},
                                    std::vector<std::uint8_t>{}, Tokens::TransferFlags{}, Tokens::Terms{});
         INFO(trace.trace().error.value_or(""));
         REQUIRE(trace.succeeded());
      }

      // The node's configuration: these members, and the inviting account
      void configure(const std::string& members)
      {
         auto reply = t.http(XSignup::service)
                          .put<HttpReply>("/config",
                                          RawJson{R"({"inviter":"signupsvc",)" + members + "}"});
         INFO(textOf(reply));
         REQUIRE(reply.status == HttpStatus::ok);
      }
      // ... with a provider that has pages of its own
      // (Its client secret is in the node's vault, as an admin sets one.)
      void configureProvider(bool open)
      {
         configure(std::format(R"("open":{},"dev_provider":true,)"
                               R"("providers":[{{"name":"x","client_id":"cid"}}])",
                               open ? "true" : "false"));
         t.setVaultSecret("x-signup.x", "sec");
      }

      auto as(const Guest& guest) { return t.http(XSignup::service).auth_bearer(guest.token); }

      Status status(const Guest& guest) { return as(guest).get<Status>("/status"); }
      Status status() { return t.http(XSignup::service).get<Status>("/status"); }
      InviterInfo inviterInfo() { return t.http(XSignup::service).get<InviterInfo>("/inviter"); }

      void push(const IssuedTransaction& issued)
      {
         auto trx = psio::from_pssz<SignedTransaction>(issued.transaction);
         // Signed from the head block's time, for at most what a signer
         // may give: not sequenced, after the head, at most eight seconds
         // after it. (Blocks pushed since it was issued only add to the
         // head's time.)
         auto status = t.kvGet<StatusRow>(StatusRow::db, statusKey()).value();
         REQUIRE(status.head);
         auto         head       = status.head->header.time;
         TimePointSec expiration = trx.transaction->tapos().expiration();
         CHECK(trx.transaction->tapos().flags() == 0);
         CHECK(expiration <= std::chrono::floor<Seconds>(head) + SystemService::hashSignAhead);
         CHECK(issued.valid_seconds <= SystemService::hashSignAhead.count());
         nextBlock();
         auto trace = t.pushTransaction(std::move(trx));
         INFO(trace.error.value_or(""));
         REQUIRE(!trace.error);
      }

      // The account as auth-sig's query service reports it
      AccountView record(AccountNumber account)
      {
         auto query = std::format(
             R"(query {{ account(name: "{}") {{ owner {{ key seq }} active {{ key seq }} partner state priorOwners {{ expires }} }} }})",
             account.str());
         auto res  = t.post(AuthSig::AuthSig::service, "/graphql", GraphQLBody{query});
         auto body = std::string(res.body.begin(), res.body.end());
         UNSCOPED_INFO(body);
         return psio::from_ijson<AccountReply>(body).data.account.value();
      }

      // An action of `account`, signed with `key`
      void act(Action action, const Key& key)
      {
         nextBlock();
         // The same action is sent more than once: the expiration tells
         // the transactions apart. (At most ten seconds after the block's
         // time: the chain accepts no more of a transaction that is not
         // sequenced.)
         auto trace = t.pushTransaction(t.makeTransaction({std::move(action)}, 2 + sent++ % 8),
                                        {key.pair()});
         INFO(trace.error.value_or(""));
         REQUIRE(!trace.error);
      }

      // The browser the fixture is: the ticket cookies this host gave it,
      // by name. A request about a ticket shows that ticket's cookie (a
      // browser shows all of them; the service reads that one).
      std::map<std::string, std::string> jar;

      static std::string ticketCookieName(const std::string& ticket)
      {
         auto hash = sha256(ticket.data(), ticket.size());
         return "__Host-SIGNUP-T-" + hex(std::vector<char>(hash.begin(), hash.end())).substr(0, 8);
      }

      void keep(const HttpReply& reply)
      {
         for (const auto& h : reply.headers)
            if (h.matches("set-cookie") && h.value.starts_with("__Host-SIGNUP-T-"))
            {
               auto pair = h.value.substr(0, h.value.find(';'));
               auto eq   = pair.find('=');
               if (eq + 1 == pair.size())
                  jar.erase(pair.substr(0, eq));
               else
                  jar[pair.substr(0, eq)] = pair.substr(eq + 1);
            }
      }

      // The cookie ("name=value") this browser holds for a ticket, or nothing
      std::string cookieOf(const std::string& ticket)
      {
         auto name = ticketCookieName(ticket);
         auto pos  = jar.find(name);
         return pos == jar.end() ? std::string{} : name + "=" + pos->second;
      }

      // The same, for the ticket a request's body names
      std::string cookieFor(const std::string& json)
      {
         const std::string key = "\"ticket\":\"";
         auto              pos = json.find(key);
         if (pos == std::string::npos)
            return {};
         auto start = pos + key.size();
         return cookieOf(json.substr(start, json.find('"', start) - start));
      }

      std::string ticketBody(const std::string& ticket)
      {
         return std::format(R"({{"ticket":"{}"}})", ticket);
      }

      // What x-timer does on a node every half second while invite
      // requests wait. The tester has no timers.
      void poll()
      {
         // A request ends the block in production: the run below reads the head.
         (void)t.http(XSignup::service).get<HttpReply>("/check_name?name=nobody");
         Action act{.sender  = XTimer::service,
                    .service = XSignup::service,
                    .method  = MethodNumber{"onPoll"},
                    .rawData = psio::to_pssz(std::tuple(std::uint64_t{0}))};
         auto   trace = tester::runAction(t.nativeHandle(), RunMode::rpc, true, act);
         INFO(trace.error.value_or(""));
         REQUIRE(!trace.error);
      }

      // What the node took from the service is in a block.
      void settle()
      {
         (void)t.http(XSignup::service).get<HttpReply>("/check_name?name=nobody");
         nextBlock();
         (void)t.http(XSignup::service).get<HttpReply>("/check_name?name=nobody");
      }

      bool taken(const std::string& name)
      {
         return t.http(XSignup::service).get<NameReply>("/check_name?name=" + name).taken;
      }

      // A request of the service's own pages, or one with another Origin,
      // or (empty) with none
      HttpRequest ownRequest(const std::string&                path,
                             const std::string&                json,
                             const std::string&                origin = ownOrigin,
                             const std::optional<std::string>& cookie = std::nullopt)
      {
         HttpRequestBuilder builder{XSignup::service};
         if (!origin.empty())
            builder.header("Origin", origin);
         if (auto shown = cookie.value_or(cookieFor(json)); !shown.empty())
            builder.header("Cookie", shown);
         return builder.post(path, RawJson{json});
      }
      HttpReply own(const std::string&                path,
                    const std::string&                json,
                    const std::string&                origin = ownOrigin,
                    const std::optional<std::string>& cookie = std::nullopt)
      {
         auto reply = t.http(ownRequest(path, json, origin, cookie));
         keep(reply);
         return reply;
      }
      HttpReply begin(const std::string& provider)
      {
         return own("/begin", std::format(R"({{"provider":"{}"}})", provider));
      }
      BeginReply begun(const std::string& provider)
      {
         auto reply = begin(provider);
         INFO(textOf(reply));
         REQUIRE(reply.status == HttpStatus::ok);
         return psio::from_ijson<BeginReply>(textOf(reply));
      }
      HttpReply info(const std::string& ticket) { return own("/ticket/info", ticketBody(ticket)); }
      TicketInfo infoOf(const std::string& ticket)
      {
         auto reply = info(ticket);
         INFO(textOf(reply));
         REQUIRE(reply.status == HttpStatus::ok);
         return psio::from_ijson<TicketInfo>(textOf(reply));
      }

      // What the page sends of an invite's key: its fingerprint, and the
      // key sealed under a secret the page keeps (here: text of that shape)
      static std::string fingerprintOf(const Key& key)
      {
         auto hash = sha256(key.pub.data.data(), key.pub.data.size());
         return hex(std::vector<char>(hash.begin(), hash.end()));
      }
      std::string inviteBody(const std::string& ticket, const Key& key)
      {
         return std::format(R"({{"ticket":"{}","fingerprint":"{}","sealed":"{}"}})", ticket,
                            fingerprintOf(key), std::string(180, 'A'));
      }
      // An invite request and its answer. One that waits for its invite is
      // answered when the service next looks.
      HttpReply invite(const std::string&                json,
                       const std::string&                origin = ownOrigin,
                       const std::optional<std::string>& cookie = std::nullopt)
      {
         auto pending = t.asyncHttp(ownRequest("/invite", json, origin, cookie));
         auto reply   = pending.poll();
         if (!reply)
         {
            poll();
            reply = pending.get();
         }
         keep(*reply);
         return *reply;
      }
      HttpReply invite(const std::string& ticket, const Key& key)
      {
         return invite(inviteBody(ticket, key));
      }
      Invited invited(const std::string& ticket, const Key& key)
      {
         auto reply = invite(ticket, key);
         INFO(textOf(reply));
         REQUIRE(reply.status == HttpStatus::ok);
         REQUIRE(reply.contentType == "application/json");
         return psio::from_ijson<Invited>(textOf(reply));
      }

      // The invite service's record of an invite
      UserService::InviteNs::GiftRecord gift(std::uint32_t id)
      {
         auto found = t.from(producer).to<Invite>().getGift(id).returnVal();
         REQUIRE(found.has_value());
         return *found;
      }

      // Whoever holds an invite's key creates the account with it: the one
      // action, sent as the credential's sender and signed with that key.
      void accept(const Key& inviteKey, AccountNumber name, const Key& owner, const Key& active)
      {
         nextBlock();
         transactor<Invite> service{Credentials::CREDENTIAL_SENDER, Invite::service};
         auto               trace = t.pushTransaction(
             t.makeTransaction({service.newAccount(name, KeySpec{owner.pub, 11, {}},
                                                   KeySpec{active.pub, 12, {}})},
                               2 + sent++ % 8),
             {inviteKey.pair()});
         INFO(trace.error.value_or(""));
         REQUIRE(!trace.error);
      }

      // A sign-up from the first page to the account: the development
      // provider, the invite, its acceptance.
      void signUp(AccountNumber name, const Key& owner, const Key& active)
      {
         Key  inviteKey;
         auto ticket = begun("dev").ticket;
         (void)invited(ticket, inviteKey);
         accept(inviteKey, name, owner, active);
      }

      // A recovery grant for `guest` on `account`, through the development provider
      HttpReply recover(const Guest& guest, AccountNumber account)
      {
         return as(guest).post<HttpReply>(
             "/oauth/start",
             StartRequest{.provider = "dev", .purpose = "recover", .account = account});
      }
   };
}  // namespace

TEST_CASE("x-signup: the node makes the invite of a ticket, and the account it makes is the inviter's to stand by")
{
   Fixture f{true};
   Key     inviteKey, owner, active;
   auto    name = AccountNumber{"invited01"};

   // What the first page is told: the node invites, who invites, and what
   // the invite carries (the gift the operator set; one standard buffer of
   // fuel, since no fuel was set).
   auto status = f.status();
   CHECK(status.open);
   CHECK(status.inviter == inviter);
   // The host's own name, as its visitors reach it: who a person signed up through.
   // (The fault: a page left with an account's name, `signupsvc`, to show for it.)
   CHECK(status.host == "psibase.io");
   CHECK(status.gift == "100");
   // (The fault: the token shown by anything but its label, or by none.)
   CHECK(status.unit == f.tokenLabel());
   CHECK(!status.fuel.empty());
   CHECK(status.fuel != "0");
   // THESE TERMS ARE GIVEN ON A NETWORK WITH NO FAVOR SERVICE: the account
   // `favor` holds no code on this chain. (The fault: terms refused, or a
   // node said not to invite, for want of a service x-signup never calls.)
   CHECK(!f.t.kvGet<CodeRow>(CodeRow::db, codeKey(AccountNumber{"favor"})).has_value());

   auto ticket = f.begun("dev").ticket;
   CHECK(f.infoOf(ticket).state == "verified");
   CHECK(f.inviterInfo().made_total == 0);

   // THE INVITE: made by the node as its inviting account, and handed to
   // the node by the service itself. Nobody pushed anything.
   auto reply = f.invite(ticket, inviteKey);
   INFO(textOf(reply));
   REQUIRE(reply.status == HttpStatus::ok);
   CHECK(headerOf(reply, "cache-control") == "no-store");
   // (Read by this host's own page: it names no other origin.)
   CHECK(headerOf(reply, "access-control-allow-origin").empty());
   auto made = psio::from_ijson<Invited>(textOf(reply));
   CHECK(made.id != 0);
   // The id as the invite's address has it: base 36.
   CHECK(std::stoull(made.address, nullptr, 36) == made.id);
   // The link's secret was never sent, and nothing of an answer is one.
   auto record = f.gift(made.id);
   CHECK(record.inviter == inviter);
   // IT IS A HOST'S INVITE, by the invite's own record: a page reads that and
   // compares no account's name. And no favor comes of it.
   // (The faults: a host's invite that reads as a person's; a favor promised
   // toward the account the host signs people up as.)
   CHECK(record.fromHost);
   CHECK(record.favor == 0);
   CHECK(record.state == GiftState::open);
   CHECK(record.gift.value == 100 * psi);
   CHECK(record.fuel.value > 0);
   CHECK(record.account == AccountNumber{});
   CHECK(f.inviterInfo().made_total == 1);
   CHECK(f.inviterInfo().made_today == 1);
   CHECK(f.inviterInfo().unfinished == 1);

   // Asking again with the same key (a reload of the page) is answered at
   // once with the same invite, and makes no other.
   {
      auto pending = f.t.asyncHttp(f.ownRequest("/invite", f.inviteBody(ticket, inviteKey)));
      auto answer  = pending.poll();
      REQUIRE(answer.has_value());
      CHECK(psio::from_ijson<Invited>(textOf(*answer)).id == made.id);
      CHECK(f.inviterInfo().made_total == 1);
   }

   // WHOEVER HOLDS THE INVITE'S KEY MAKES THE ACCOUNT, as with any invite.
   // This service made none and was told no account's key.
   CHECK(!f.taken("invited01"));
   f.accept(inviteKey, name, owner, active);
   auto account = f.record(name);
   CHECK(account.owner.key == owner.pub);
   CHECK(account.owner.seq == 11);
   CHECK(account.active.key == active.pub);
   CHECK(account.active.seq == 12);
   // ITS RECOVERY PARTNER IS THE INVITING ACCOUNT: the invite's maker.
   CHECK(account.partner == inviter);
   // The invite's record says to anybody that it was used, and to its
   // inviter alone which account it made (gofractally/psibase#2532): the
   // producer, who asks here, is not told. This service asks as the
   // inviting account and is (below: it names the account).
   record = f.gift(made.id);
   CHECK(record.state == GiftState::used);
   CHECK(record.account == AccountNumber{});
   CHECK(record.fromHost);

   // ONE IDENTITY, ONE ACCOUNT: the invite was used, and this sign-in gets
   // no other, with the same key or another.
   for (const Key& key : {inviteKey, Key{}})
   {
      auto again = f.invite(ticket, key);
      CHECK(again.status == HttpStatus::conflict);
      auto said = saidBy(again);
      CHECK(said.code == "has-account");
      CHECK(said.error.find("invited01") != std::string::npos);
   }
   CHECK(f.inviterInfo().made_total == 1);

   // Each sign-up through the development provider is an identity of its
   // own: another is given another invite.
   {
      Key  k;
      auto next = f.begun("dev").ticket;
      CHECK(f.invited(next, k).id != made.id);
      CHECK(f.inviterInfo().made_total == 2);
   }
}

TEST_CASE("x-signup: the operator's limits, in words a page can show")
{
   Fixture f{true};

   // Two a day, whoever asks.
   f.configure(R"("open":true,"dev_provider":true,"max_per_day":2)");
   Key  k1, k2, k3;
   auto first  = f.invited(f.begun("dev").ticket, k1);
   auto second = f.invited(f.begun("dev").ticket, k2);
   CHECK(first.id != second.id);
   auto third = f.begun("dev").ticket;
   {
      auto reply = f.invite(third, k3);
      CHECK(reply.status == HttpStatus::tooManyRequests);
      auto said = saidBy(reply);
      CHECK(said.code == "limit-day");
      CHECK(said.error == "This network has given out all the invitations it gives in a day. Come "
                          "back tomorrow, or ask someone who has an account to invite you.");
      // Nothing was made, and nothing is held against the sign-in.
      CHECK(f.inviterInfo().made_total == 2);
   }

   // The day's limit raised, and a limit on all there will ever be.
   f.configure(R"("open":true,"dev_provider":true,"max_per_day":50,"max_total":3)");
   CHECK(f.invited(third, k3).id != 0);
   {
      Key  k;
      auto reply = f.invite(f.begun("dev").ticket, k);
      CHECK(reply.status == HttpStatus::tooManyRequests);
      auto said = saidBy(reply);
      CHECK(said.code == "limit-total");
      CHECK(said.error == "This network has given out all the invitations it had to give. Ask "
                          "someone who has an account to invite you.");
   }
   CHECK(f.inviterInfo().made_total == 3);

   // No limit on the total: the default.
   f.configure(R"("open":true,"dev_provider":true)");
   auto config = f.t.http(XSignup::service).get<ConfigView>("/config");
   CHECK(config.max_per_day == 100);
   CHECK(!config.max_total);
   CHECK(config.gift == "100");
   CHECK(!config.fuel);
   CHECK(config.inviter == inviter);

   // ONE SIGN-IN IS GIVEN A FEW INVITES A DAY. The browser that had the
   // link's secret is gone, and asks with a new key: the invite nobody used
   // is taken back and another made, in one transaction.
   auto ticket = f.begun("dev").ticket;
   Key  a, b, c, d;
   auto one = f.invited(ticket, a);
   auto two = f.invited(ticket, b);
   CHECK(two.id != one.id);
   CHECK(f.gift(one.id).state == GiftState::cancelled);
   CHECK(f.gift(two.id).state == GiftState::open);
   auto three = f.invited(ticket, c);
   CHECK(f.gift(two.id).state == GiftState::cancelled);
   CHECK(f.gift(three.id).state == GiftState::open);
   {
      auto reply = f.invite(ticket, d);
      CHECK(reply.status == HttpStatus::tooManyRequests);
      CHECK(codeOf(reply) == "limit-identity");
      CHECK(f.gift(three.id).state == GiftState::open);
   }
   // The one that stands is the one that makes the account.
   Key owner, active;
   f.accept(c, AccountNumber{"thirdkey1"}, owner, active);
   CHECK(f.record(AccountNumber{"thirdkey1"}).partner == inviter);
   // (The keys of the invites taken back open nothing.)
   {
      f.nextBlock();
      transactor<Invite> service{Credentials::CREDENTIAL_SENDER, Invite::service};
      auto               trace = f.t.pushTransaction(
          f.t.makeTransaction({service.newAccount(AccountNumber{"firstkey1"},
                                                  KeySpec{owner.pub, 1, {}},
                                                  KeySpec{active.pub, 2, {}})}),
          {a.pair()});
      CHECK(trace.error.has_value());
      CHECK(!f.taken("firstkey1"));
   }
}

TEST_CASE("x-signup: what an invite gives is the operator's setting")
{
   Fixture f{true};

   // No gift: the account is given fuel, and nothing to spend.
   f.configure(R"("open":true,"dev_provider":true,"gift":"0")");
   CHECK(f.status().gift == "0");
   CHECK(f.status().open);
   {
      Key  k;
      auto record = f.gift(f.invited(f.begun("dev").ticket, k).id);
      CHECK(record.gift.value == 0);
      CHECK(record.fuel.value > 0);
      // ... and the account is made all the same.
      Key owner, active;
      f.accept(k, AccountNumber{"nogift001"}, owner, active);
      CHECK(f.record(AccountNumber{"nogift001"}).partner == inviter);
   }

   // A gift and a fuel of the operator's own choosing, with decimal places.
   f.configure(R"("open":true,"dev_provider":true,"gift":"2.5","fuel":"7")");
   CHECK(f.status().gift == "2.5");
   CHECK(f.status().fuel == "7");
   {
      Key  k;
      auto record = f.gift(f.invited(f.begun("dev").ticket, k).id);
      CHECK(record.gift.value == 2 * psi + psi / 2);
      CHECK(record.fuel.value == 7 * psi);
   }

   // What is no setting is refused when it is written, in words.
   auto put = [&](const std::string& json)
   { return f.t.http(XSignup::service).put<HttpReply>("/config", RawJson{json}); };
   for (const std::string bad :
        {R"({"gift":"lots"})", R"({"gift":"-1"})", R"({"gift":"1."})", R"({"gift":".5"})",
         R"({"gift":"1.2.3"})", R"({"gift":""})", R"({"fuel":"1e3"})",
         R"({"gift":"0","fuel":"0"})", R"({"gift":"0.0","fuel":"0.00"})", R"({"inviter":""})",
         R"({"max_per_day":"many"})", R"(nonsense)"})
   {
      INFO(bad);
      auto reply = put(bad);
      CHECK(reply.status == HttpStatus::badRequest);
      CHECK(!errorOf(reply).empty());
   }
   // (Nothing of them was kept.)
   CHECK(f.status().gift == "2.5");

   // More places than the network's token has: the node says it cannot
   // invite, and makes nothing.
   f.configure(R"("open":true,"dev_provider":true,"gift":"1.00001")");
   CHECK(!f.status().open);
   {
      Key  k;
      auto reply = f.invite(f.begun("dev").ticket, k);
      CHECK(reply.status == HttpStatus::serviceUnavailable);
      auto said = saidBy(reply);
      CHECK(said.code == "closed");
      CHECK(said.error.find("not an amount of the network's token") != std::string::npos);
   }

   // A node that has stopped inviting begins no sign-up and makes no invite.
   f.configure(R"("open":true,"dev_provider":true)");
   auto begunBefore = f.begun("dev").ticket;
   f.configure(R"("open":false,"dev_provider":true)");
   CHECK(!f.status().open);
   CHECK(f.begin("dev").status == HttpStatus::forbidden);
   {
      Key  k;
      auto reply = f.invite(begunBefore, k);
      CHECK(reply.status == HttpStatus::serviceUnavailable);
      CHECK(codeOf(reply) == "closed");
   }
}

TEST_CASE("x-signup: an invite nobody used gives back what it held, and a used one is deleted")
{
   Fixture f{true};
   Key     usedKey, unusedKey, owner, active;
   auto    used   = f.invited(f.begun("dev").ticket, usedKey);
   auto    unused = f.invited(f.begun("dev").ticket, unusedKey);
   f.accept(usedKey, AccountNumber{"usedone01"}, owner, active);
   CHECK(f.inviterInfo().unfinished == 2);
   auto exists = [&](std::uint32_t id)
   { return f.t.from(producer).to<Invite>().getInvite(id).returnVal().has_value(); };
   CHECK(exists(used.id));
   CHECK(exists(unused.id));

   // A week and a little later the unused invite has expired. The next
   // invite that is asked for looks at those two: the used one's row and
   // credential are deleted, and what the unused one held is taken back.
   f.t.startBlock((7 * 24 * 60 * 60 + 60) * 1000);
   Key  k;
   auto next = f.invited(f.begun("dev").ticket, k);
   f.settle();
   CHECK(!exists(used.id));
   CHECK(f.gift(used.id).state == GiftState::used);
   CHECK(!exists(unused.id));
   CHECK(f.gift(unused.id).state == GiftState::expired);
   CHECK(exists(next.id));
   CHECK(f.gift(next.id).state == GiftState::open);
   // Only the new one is unfinished.
   CHECK(f.inviterInfo().unfinished == 1);
}

TEST_CASE("x-signup: encrypted account lists")
{
   Fixture     f;
   auto        guest   = TestGuest::login(f.t);
   auto        other   = TestGuest::login(f.t);
   std::string locator = std::string(62, 'a') + "07";
   auto        path    = "/list/" + locator;
   auto        client  = [&] { return f.t.http(XSignup::service); };

   auto blobOf = [](char fill) { return std::vector<char>(4096, fill); };
   auto message = [&](std::string_view loc, std::uint64_t version, const std::vector<char>& blob)
   {
      auto hash = sha256(blob.data(), blob.size());
      return std::format("psibase account list\n{}\n{}\n{}", loc, version,
                         hex({reinterpret_cast<const char*>(hash.data()), hash.size()}));
   };
   // A write as a browser makes it: in `session`'s guest session, naming
   // `claimed`'s key, signed by `signer`. All three are one guest unless a
   // case says otherwise.
   auto write = [&](const Guest& signer, std::uint64_t version, const std::vector<char>& blob,
                    const Guest* claimed = nullptr, const Guest* session = nullptr)
   {
      return f.as(session ? *session : signer)
          .put<HttpReply>(path, ListWrite{blob, (claimed ? *claimed : signer).keyBytes(), version,
                                          signer.sign(message(locator, version, blob))});
   };

   // Nothing there yet. Reading needs no session.
   CHECK(client().get<HttpReply>(path).status == HttpStatus::notFound);
   CHECK(client().get<HttpReply>("/list/xyz").status == HttpStatus::badRequest);
   CHECK(client().get<HttpReply>("/list/" + std::string(64, 'A')).status ==
         HttpStatus::badRequest);

   // Writing needs a passkey session, however well the write is signed.
   {
      ListWrite good{blobOf('x'), guest.keyBytes(), 1, guest.sign(message(locator, 1, blobOf('x')))};
      CHECK(client().put<HttpReply>(path, good).status == HttpStatus::unauthorized);
      CHECK(client().auth_bearer("not-a-token").put<HttpReply>(path, good).status ==
            HttpStatus::unauthorized);
      // And the session must be the one of the key that signs.
      CHECK(f.as(other).put<HttpReply>(path, good).status == HttpStatus::forbidden);
   }
   CHECK(client().get<HttpReply>(path).status == HttpStatus::notFound);

   // The size is fixed.
   CHECK(write(guest, 1, std::vector<char>(4095, 'x')).status == HttpStatus::badRequest);
   CHECK(write(guest, 1, std::vector<char>(4097, 'x')).status == HttpStatus::badRequest);
   CHECK(write(guest, 1, {}).status == HttpStatus::badRequest);
   // A body far past what a list takes is refused unread.
   CHECK(write(guest, 1, std::vector<char>(8192, 'x')).status == HttpStatus::contentTooLarge);
   CHECK(write(guest, 1, std::vector<char>(1 << 20, 'x')).status == HttpStatus::contentTooLarge);
   CHECK(client().get<HttpReply>(path).status == HttpStatus::notFound);

   // The signature must be the named key's, over this locator, version and blob.
   CHECK(write(other, 1, blobOf('x'), &guest, &guest).status != HttpStatus::ok);
   {
      // signed for another version
      auto reply = f.as(guest).put<HttpReply>(
          path, ListWrite{blobOf('x'), guest.keyBytes(), 2,
                          guest.sign(message(locator, 1, blobOf('x')))});
      CHECK(reply.status != HttpStatus::ok);
      // for another blob
      reply = f.as(guest).put<HttpReply>(
          path, ListWrite{blobOf('x'), guest.keyBytes(), 1,
                          guest.sign(message(locator, 1, blobOf('y')))});
      CHECK(reply.status != HttpStatus::ok);
      // for another locator
      reply = f.as(guest).put<HttpReply>(
          path, ListWrite{blobOf('x'), guest.keyBytes(), 1,
                          guest.sign(message(std::string(64, 'b'), 1, blobOf('x')))});
      CHECK(reply.status != HttpStatus::ok);
      // a signature of the wrong length
      reply = f.as(guest).put<HttpReply>(
          path, ListWrite{blobOf('x'), guest.keyBytes(), 1, std::vector<char>(63, 1)});
      CHECK(reply.status == HttpStatus::badRequest);
   }
   CHECK(client().get<HttpReply>(path).status == HttpStatus::notFound);

   // The first write binds the locator to its passkey identity. Anyone who
   // knows the locator reads it, with no session.
   REQUIRE(write(guest, 1, blobOf('x')).status == HttpStatus::ok);
   auto stored = client().get<ListReply>(path);
   CHECK(stored.version == 1);
   CHECK(stored.blob == blobOf('x'));

   // Another identity cannot replace it, whatever the version.
   CHECK(write(other, 2, blobOf('z')).status == HttpStatus::forbidden);
   // Nor with the owner's key named, in its own session or (without the
   // owner's signature) in the owner's.
   CHECK(write(other, 2, blobOf('z'), &guest).status == HttpStatus::forbidden);
   CHECK(write(other, 2, blobOf('z'), &guest, &guest).status != HttpStatus::ok);
   CHECK(client().get<ListReply>(path).blob == blobOf('x'));
   // The same key must raise the version.
   CHECK(write(guest, 1, blobOf('y')).status == HttpStatus::conflict);
   CHECK(write(guest, 0, blobOf('y')).status == HttpStatus::conflict);
   CHECK(client().get<ListReply>(path).blob == blobOf('x'));
   REQUIRE(write(guest, 5, blobOf('y')).status == HttpStatus::ok);
   stored = client().get<ListReply>(path);
   CHECK(stored.version == 5);
   CHECK(stored.blob == blobOf('y'));
   // Not back down
   CHECK(write(guest, 4, blobOf('x')).status == HttpStatus::conflict);

   // Another locator is another list, and may be anybody's.
   locator = std::string(64, 'c');
   path    = "/list/" + locator;
   REQUIRE(write(other, 1, blobOf('o')).status == HttpStatus::ok);
   CHECK(client().get<ListReply>(path).blob == blobOf('o'));
   CHECK(client().get<ListReply>("/list/" + std::string(62, 'a') + "07").blob == blobOf('y'));

   // Only the supervisor's pages may read the replies.
   auto reply = f.t.http(XSignup::service)
                    .header("Origin", "https://supervisor.psibase.io")
                    .get<HttpReply>(path);
   auto allowed = [](const HttpReply& r) -> std::string
   {
      for (auto& h : r.headers)
         if (h.matches("access-control-allow-origin"))
            return h.value;
      return {};
   };
   CHECK(allowed(reply) == "https://supervisor.psibase.io");
   reply = f.t.http(XSignup::service)
               .header("Origin", "https://evil.psibase.io")
               .get<HttpReply>(path);
   CHECK(allowed(reply).empty());
}

// A LIST'S WRITE IS SIGNED BY A KEY NO SERVICE HAS STORED
// (doc/consensus/claims-build.md, 3.5, "Who moves to it"). Its checker is
// the account the table of verifiers names for the key's type; what checks
// the signature is the code that account holds when the write is answered,
// asked by its hash (`psibase::checkerHash`, then
// `psibase::checkerAccepts`).
//
// WRITTEN, NOT BUILT OR RUN: the first whole build runs it. It passes only
// on the Rust tester: the node program written in C++ refuses the value 3
// of `call`'s flags until its half of 3.5 is built
// (gofractally/psibase#3275; rust/node/psitest/compare.py, RUST_ONLY). The
// same holds for every case of this file that opens a guest session.
TEST_CASE("x-signup: a list is written only where the code the key's checker holds accepts "
          "the signature")
{
   Fixture     f;
   auto        guest   = TestGuest::login(f.t);
   std::string locator = std::string(64, 'e');
   auto        path    = "/list/" + locator;
   auto        blobOf  = [](char fill) { return std::vector<char>(4096, fill); };
   auto        textOf  = [&](std::uint64_t version, const std::vector<char>& blob)
   {
      auto hash = sha256(blob.data(), blob.size());
      return std::format("psibase account list\n{}\n{}\n{}", locator, version,
                         hex({reinterpret_cast<const char*>(hash.data()), hash.size()}));
   };
   auto put = [&](std::uint64_t version, const std::vector<char>& blob, std::vector<char> sig)
   {
      auto reply = f.as(guest).put<HttpReply>(
          path, ListWrite{blob, guest.keyBytes(), version, std::move(sig)});
      return std::pair{reply.status, std::string{reply.body.begin(), reply.body.end()}};
   };
   auto write = [&](std::uint64_t version, const std::vector<char>& blob)
   {
      return put(version, blob, guest.sign(textOf(version, blob)));
   };
   auto stored = [&] { return f.t.http(XSignup::service).get<ListReply>(path); };
   const std::string_view notAccepted = "the claim's code did not accept the proof";

   // The key's signature of this write: stored
   REQUIRE(write(1, blobOf('x')).first == HttpStatus::ok);
   CHECK(stored().version == 1);

   // A signature with one bit changed: the checker's no, in the door's
   // words, and the list is the one it was. (The fault: a write that goes
   // on whatever it was answered.)
   {
      auto sig = guest.sign(textOf(2, blobOf('y')));
      sig[5]  ^= 1;
      auto [status, text] = put(2, blobOf('y'), sig);
      INFO(text);
      CHECK(status == HttpStatus::internalServerError);
      CHECK(text.find(notAccepted) != std::string::npos);
      CHECK(stored().version == 1);
   }

   // THE HASH IS READ WHEN THE WRITE IS ANSWERED: the checker's account is
   // given other code, which answers every signature `false` and does not
   // abort (CheckerStub, packages/psibase_tests). The signature is the
   // key's, and it is that code which is asked now. (The faults: a hash
   // kept in the node's own data; a write stored because the code "did
   // not abort".)
   const auto          checker = requireVerifierFor(guest.keyBytes());
   transactor<SetCode> setCode{checker, SetCode::service};
   {
      const auto stated = notCompressed(readWholeFile("CheckerStub.wasm"));
      expect(f.t.pushTransaction(f.t.makeTransaction(
          {setCode.setCode(checker, 0, 0, stated.inflatedSize, stated.code)})));
      f.nextBlock();
      auto [status, text] = write(2, blobOf('y'));
      INFO(text);
      CHECK(status == HttpStatus::internalServerError);
      CHECK(text.find(notAccepted) != std::string::npos);
   }

   // A CHECKER ACCOUNT THAT HOLDS NO CODE: the account lets go of its
   // code. The write is refused in words, and nothing is asked. (The
   // fault: a write that asks the hash of an account without code.)
   {
      expect(f.t.pushTransaction(
          f.t.makeTransaction({setCode.setCode(checker, 0, 0, 0, std::vector<char>{})})));
      f.nextBlock();
      auto [status, text] = write(2, blobOf('y'));
      INFO(text);
      CHECK(status == HttpStatus::badRequest);
      CHECK(text.find("holds no code") != std::string::npos);
   }
   // and the list is the one it was
   CHECK(stored().version == 1);
   CHECK(stored().blob == blobOf('x'));
}

// A VERIFIER OF THE CHAIN IS AN ACCOUNT OF THE TABLE THAT CARRIES THE FLAG
// `isVerify`, which the chain's own authority alone gives
// (psibase/checker.hpp, checkerCode): any sender can make an account of the
// table that the chain does not have, and give it any code. The key type's
// checker account keeps its code here, the real checker, which accepts the
// very signature of the write, and loses the flag: the write is refused in
// words and the list is the one it was.
//
// Fails where the write asks "does the account hold code" and no more: the
// code accepts the signature and the write is stored.
//
// WRITTEN, NOT BUILT OR RUN. It passes only on the Rust tester (the guest
// session and the first write have the checker's code asked):
// gofractally/psibase#3275.
TEST_CASE("x-signup: a list is not written where the key's checker account holds code without "
          "the verify flag")
{
   Fixture     f;
   auto        guest   = TestGuest::login(f.t);
   std::string locator = std::string(64, 'f');
   auto        path    = "/list/" + locator;
   auto        blobOf  = [](char fill) { return std::vector<char>(4096, fill); };
   auto        write   = [&](std::uint64_t version, const std::vector<char>& blob)
   {
      auto hash = sha256(blob.data(), blob.size());
      auto text = std::format("psibase account list\n{}\n{}\n{}", locator, version,
                              hex({reinterpret_cast<const char*>(hash.data()), hash.size()}));
      auto reply = f.as(guest).put<HttpReply>(
          path, ListWrite{blob, guest.keyBytes(), version, guest.sign(text)});
      return std::pair{reply.status, std::string{reply.body.begin(), reply.body.end()}};
   };
   auto stored = [&] { return f.t.http(XSignup::service).get<ListReply>(path); };

   // With the flag: stored
   REQUIRE(write(1, blobOf('x')).first == HttpStatus::ok);
   CHECK(stored().version == 1);

   // The chain's authority takes the flag; the account keeps its code
   const auto checker = requireVerifierFor(guest.keyBytes());
   const auto before  = f.t.kvGet<CodeRow>(CodeRow::db, codeKey(checker));
   REQUIRE(before.has_value());
   REQUIRE((before->flags & CodeRow::isVerify) != 0);
   REQUIRE(f.t.from(SetCode::service).to<SetCode>().setFlags(checker, 0).succeeded());
   f.nextBlock();
   const auto after = f.t.kvGet<CodeRow>(CodeRow::db, codeKey(checker));
   REQUIRE(after.has_value());
   REQUIRE((after->flags & CodeRow::isVerify) == 0);
   REQUIRE(after->codeHash == before->codeHash);
   REQUIRE(after->codeHash != Checksum256{});

   auto [status, text] = write(2, blobOf('y'));
   INFO(text);
   CHECK(status == HttpStatus::badRequest);
   CHECK(text.find("This chain holds no code that checks this kind of key.") != std::string::npos);
   // and the list is the one it was
   CHECK(stored().version == 1);
   CHECK(stored().blob == blobOf('x'));
}

TEST_CASE("x-signup: one passkey identity keeps few account lists and writes them slowly")
{
   Fixture f;
   auto    hoarder = TestGuest::login(f.t);
   auto    writer  = TestGuest::login(f.t);
   auto    client  = [&] { return f.t.http(XSignup::service); };

   auto locatorOf = [](int i) { return std::format("{:064x}", 0xd00 + i); };
   auto write     = [&](const Guest& g, const std::string& locator, std::uint64_t version, char fill)
   {
      std::vector<char> blob(4096, fill);
      auto              hash = sha256(blob.data(), blob.size());
      auto              text =
          std::format("psibase account list\n{}\n{}\n{}", locator, version,
                      hex({reinterpret_cast<const char*>(hash.data()), hash.size()}));
      return f.as(g).put<HttpReply>("/list/" + locator,
                                    ListWrite{blob, g.keyBytes(), version, g.sign(text)});
   };

   // Four lists, and no fifth.
   for (int i = 0; i < 4; ++i)
      REQUIRE(write(hoarder, locatorOf(i), 1, 'h').status == HttpStatus::ok);
   CHECK(write(hoarder, locatorOf(4), 1, 'h').status == HttpStatus::forbidden);
   CHECK(client().get<HttpReply>("/list/" + locatorOf(4)).status == HttpStatus::notFound);
   // The ones it has can still be replaced,
   CHECK(write(hoarder, locatorOf(0), 2, 'i').status == HttpStatus::ok);
   // and the limit is each identity's own.
   CHECK(write(writer, locatorOf(4), 1, 'w').status == HttpStatus::ok);

   // Twenty write attempts in a window (the writer has made one), and then
   // none until it ends.
   for (std::uint64_t version = 2; version <= 20; ++version)
      REQUIRE(write(writer, locatorOf(4), version, 'w').status == HttpStatus::ok);
   auto refused = write(writer, locatorOf(4), 21, 'x');
   CHECK(refused.status == HttpStatus::serviceUnavailable);
   CHECK(std::ranges::any_of(refused.headers,
                             [](const auto& h) { return h.matches("retry-after"); }));
   auto kept = client().get<ListReply>("/list/" + locatorOf(4));
   CHECK(kept.version == 20);
   CHECK(kept.blob == std::vector<char>(4096, 'w'));
   // Reading is not counted, and neither is anyone else's writing.
   CHECK(write(hoarder, locatorOf(1), 2, 'i').status == HttpStatus::ok);
}

namespace
{
   // THE HEAD BY THE CLOCK. A fixture's chain is dated from 1970, a second
   // a block, and the service signs no transaction for a recovery partner
   // on a head that is more than a few seconds behind the node's clock
   // (VaultSign.hpp, `tooOldToSignOn`; gofractally/psibase#3474, #3562).
   // This starts a block dated `behind` seconds before the tester's
   // clock, as a node that produces dates its blocks by its clock; nothing
   // where the chain's time is there already, or past it. The next request
   // finishes that block, and reads it as the head. (The way of the
   // hand-over's case in XAdmin-test.cpp.)
   //
   // (The time is given as a skip from the head, as the case of the week
   // above gives it: a block the fixture has in production is finished
   // first and takes the second after the head, and the block started
   // here is then one second later than asked, never of that block's
   // own time.)
   void headByTheClock(Fixture& f, std::int64_t behind = 0)
   {
      auto at = f.t.kvGet<StatusRow>(StatusRow::db, statusKey());
      REQUIRE(at.has_value());
      REQUIRE(at->head.has_value());
      const std::int64_t clock = std::chrono::duration_cast<std::chrono::seconds>(
                                     std::chrono::system_clock::now().time_since_epoch())
                                     .count();
      const std::int64_t head  = secondsOf(at->head->header.time);
      if (head < clock - behind)
         f.t.startBlock((clock - behind - head - 1) * 1000);
   }
}  // namespace

TEST_CASE("x-signup: the inviting account acts as recovery partner for a user who signs in again")
{
   Fixture f{true};
   Key     owner, active;
   auto    name = AccountNumber{"recoverme"};
   f.signUp(name, owner, active);
   transactor<AuthSig::AuthSig> as{name, AuthSig::AuthSig::service};
   // From here on the chain's time is the clock's, as a node's is: before
   // the first pause, which runs out by the chain's time. (What is asked
   // of the partner on an old head: the case after this one.)
   headByTheClock(f);

   // The user comes back with a passkey: a guest.
   auto guest = TestGuest::login(f.t);
   auto again = TestGuest::login(f.t);
   REQUIRE(again.id != guest.id);

   auto partner = [&](const Guest& g, const std::string& what, PartnerRequest request)
   {
      // (on a head of now, however long the steps before it took)
      headByTheClock(f);
      return f.as(g).post<HttpReply>("/partner/" + what, request);
   };

   f.act(as.pause(), owner);
   REQUIRE(f.record(name).state == AccountState::paused);

   // Nothing without a grant
   CHECK(partner(again, "end-pause", {name}).status == HttpStatus::forbidden);
   // nor without a session
   CHECK(f.t.http(XSignup::service)
             .post<HttpReply>("/partner/end-pause", PartnerRequest{name})
             .status == HttpStatus::unauthorized);
   CHECK(!f.status(again).recovery);

   // A sign-in for an account that was not invited with it earns nothing.
   Key stranger;
   auto notOurs = AccountNumber{"notsignup"};
   REQUIRE(f.t.from(producer)
               .to<AuthSig::AuthSig>()
               .newAccount(notOurs, KeySpec::of(stranger.pub), KeySpec::of(stranger.pub),
                           std::nullopt)
               .succeeded());
   CHECK(f.recover(again, notOurs).status == HttpStatus::forbidden);
   CHECK(f.recover(again, AccountNumber{"nosuchacct"}).status == HttpStatus::forbidden);
   CHECK(!f.status(again).recovery);
   // A guest signs in here for a recovery, and says for which account.
   CHECK(f.as(again)
             .post<HttpReply>("/oauth/start",
                              StartRequest{.provider = "dev", .purpose = "recover"})
             .status == HttpStatus::badRequest);
   CHECK(f.as(again).post<HttpReply>("/oauth/start", StartRequest{.provider = "dev"}).status ==
         HttpStatus::badRequest);
   CHECK(f.as(again)
             .post<HttpReply>("/oauth/start",
                              StartRequest{.provider = "dev", .purpose = "signup"})
             .status == HttpStatus::badRequest);

   // Signing in again with the identity the account was invited with does.
   {
      auto reply = f.recover(again, name);
      REQUIRE(reply.status == HttpStatus::ok);
      auto granted = psio::from_ijson<StartReply>(textOf(reply));
      REQUIRE(granted.recovery);
      CHECK(granted.recovery->account == name);
      CHECK(granted.recovery->valid_seconds > 500);
      CHECK(granted.recovery->valid_seconds <= 600);
   }
   auto held = f.status(again).recovery;
   REQUIRE(held);
   CHECK(held->account == name);
   // The grant is the guest's who earned it, and for that account only.
   CHECK(!f.status(guest).recovery);
   CHECK(partner(guest, "end-pause", {name}).status == HttpStatus::forbidden);
   CHECK(partner(again, "end-pause", {notOurs}).status == HttpStatus::forbidden);

   // What the account is not waiting for is refused, and costs nothing.
   CHECK(partner(again, "confirm", {name}).status == HttpStatus::conflict);
   CHECK(partner(again, "reject", {name}).status == HttpStatus::conflict);
   CHECK(partner(again, "unfreeze", {name, KeyInput{owner.bytes(), 1}, KeyInput{active.bytes(), 1}})
             .status == HttpStatus::conflict);
   REQUIRE(f.status(again).recovery);

   // The inviting account ends the pause.
   {
      auto reply = partner(again, "end-pause", {name});
      REQUIRE(reply.status == HttpStatus::ok);
      f.push(psio::from_ijson<IssuedTransaction>(textOf(reply)));
   }
   CHECK(f.record(name).state == AccountState::normal);
   // One transaction per grant
   CHECK(!f.status(again).recovery);
   f.act(as.pause(), owner);
   CHECK(partner(again, "end-pause", {name}).status == HttpStatus::forbidden);
   REQUIRE(f.recover(again, name).status == HttpStatus::ok);
   {
      auto reply = partner(again, "end-pause", {name});
      REQUIRE(reply.status == HttpStatus::ok);
      f.push(psio::from_ijson<IssuedTransaction>(textOf(reply)));
   }

   auto issue = [&](const std::string& what, PartnerRequest request)
   {
      REQUIRE(f.recover(again, name).status == HttpStatus::ok);
      auto reply = partner(again, what, std::move(request));
      INFO(errorOf(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      f.push(psio::from_ijson<IssuedTransaction>(textOf(reply)));
   };

   // A pending owner change: rejected, then confirmed.
   Key owner2, active2;
   f.act(as.requestOwnerChange(KeySpec{owner2.pub, 3, {}}, KeySpec{active2.pub, 4, {}}), owner);
   // A pause with a change pending is not ended; the change is decided.
   REQUIRE(f.recover(again, name).status == HttpStatus::ok);
   CHECK(partner(again, "end-pause", {name}).status == HttpStatus::conflict);
   issue("reject", {name});
   CHECK(f.record(name).state == AccountState::normal);
   CHECK(f.record(name).owner.key == owner.pub);

   f.act(as.requestOwnerChange(KeySpec{owner2.pub, 3, {}}, KeySpec{active2.pub, 4, {}}), owner);
   issue("confirm", {name});
   auto record = f.record(name);
   CHECK(record.state == AccountState::normal);
   CHECK(record.owner.key == owner2.pub);
   CHECK(record.active.key == active2.pub);
   // Confirmed by the partner: the old owner key has no window.
   CHECK(record.priorOwners.empty());

   // A freeze, released with new keys.
   transactor<AuthSig::AuthSig> as2{name, AuthSig::AuthSig::service};
   f.act(as2.freeze(), owner2);
   REQUIRE(f.record(name).state == AccountState::frozen);
   Key owner3, active3;
   // Both keys are needed, and must be keys.
   REQUIRE(f.recover(again, name).status == HttpStatus::ok);
   CHECK(partner(again, "unfreeze", {name}).status == HttpStatus::badRequest);
   CHECK(partner(again, "unfreeze", {name, KeyInput{owner3.bytes(), 1}}).status ==
         HttpStatus::badRequest);
   issue("unfreeze", {name, KeyInput{owner3.bytes(), 21}, KeyInput{active3.bytes(), 22}});
   record = f.record(name);
   CHECK(record.state == AccountState::normal);
   CHECK(record.owner.key == owner3.pub);
   CHECK(record.owner.seq == 21);
   CHECK(record.active.key == active3.pub);
   CHECK(record.active.seq == 22);

   // Once the inviting account is no longer the account's partner, it does nothing for it.
   transactor<AuthSig::AuthSig> as3{name, AuthSig::AuthSig::service};
   f.act(as3.requestPartnerChange(std::nullopt), owner3);
   issue("confirm", {name});
   CHECK(!f.record(name).partner);
   f.act(as3.pause(), owner3);
   REQUIRE(f.recover(again, name).status == HttpStatus::ok);
   {
      auto reply = partner(again, "end-pause", {name});
      CHECK(reply.status == HttpStatus::forbidden);
      CHECK(errorOf(reply).find("not that account's recovery partner") != std::string::npos);
   }
   CHECK(f.record(name).state == AccountState::paused);
}

// THE FAULT (gofractally/psibase#3562): the partner's transaction expires
// eight seconds after the time of the head it was signed on, and the grant
// was spent for it whatever that head's time. On a node whose newest block
// was old (unlocked a moment ago, behind its chain, or its chain stopped)
// the chain refused the transaction as expired, and the person had to sign
// in with the provider once more for a second one.
TEST_CASE("x-signup: a recovery grant is kept where the node's newest block is too old to sign on")
{
   Fixture f{true};
   Key     owner, active;
   auto    name = AccountNumber{"keptgrant"};
   f.signUp(name, owner, active);
   transactor<AuthSig::AuthSig> as{name, AuthSig::AuthSig::service};

   // The user comes back with a passkey, a guest, and asks for the
   // account's pause to be ended.
   auto guest = TestGuest::login(f.t);

   auto endPause = [&]
   { return f.as(guest).post<HttpReply>("/partner/end-pause", PartnerRequest{name}); };

   // A HEAD THAT IS OLD BY THE NODE'S CLOCK: ten minutes behind it. (Not
   // the fixture's own head of 1970: a pause runs out by the chain's time,
   // a day after it began, and this one is to be there still when the
   // chain is at the clock.)
   headByTheClock(f, 10 * 60);
   f.act(as.pause(), owner);
   REQUIRE(f.record(name).state == AccountState::paused);
   REQUIRE(f.recover(guest, name).status == HttpStatus::ok);
   REQUIRE(f.status(guest).recovery);

   // Nothing is signed on it, in words of its own: not the words of a
   // vault that is locked, which this one is not.
   {
      auto reply = endPause();
      INFO(textOf(reply));
      REQUIRE(reply.status == HttpStatus::serviceUnavailable);
      auto words = errorOf(reply);
      CHECK(words.find("Nothing was signed") != std::string::npos);
      CHECK(words.find("seconds old") != std::string::npos);
      CHECK(words.find("in a few seconds") != std::string::npos);
      CHECK(words.find("locked") == std::string::npos);
   }
   // THE GRANT STAYS, and the account is as it was.
   {
      auto held = f.status(guest).recovery;
      REQUIRE(held);
      CHECK(held->account == name);
   }
   CHECK(f.record(name).state == AccountState::paused);

   // ON A HEAD OF NOW the same request is answered with the transaction:
   // by the grant the refusal left, with no sign-in in between.
   headByTheClock(f);
   {
      auto reply = endPause();
      INFO(textOf(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      f.push(psio::from_ijson<IssuedTransaction>(textOf(reply)));
   }
   CHECK(f.record(name).state == AccountState::normal);

   // THE ROAD AS IT WAS, on a head of now: that was the grant's one
   // transaction, and the next request is refused for want of a grant.
   CHECK(!f.status(guest).recovery);
   f.act(as.pause(), owner);
   {
      auto reply = endPause();
      INFO(textOf(reply));
      CHECK(reply.status == HttpStatus::forbidden);
      CHECK(errorOf(reply).find("Sign in with the provider") != std::string::npos);
   }
   CHECK(f.record(name).state == AccountState::paused);
}

TEST_CASE("x-signup: the service's own pages")
{
   Fixture f;
   auto    get = [&](const std::string& path)
   { return f.t.http(XSignup::service).get<HttpReply>(path); };
   const std::string policy =
       "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src data:; "
       "form-action 'none'; frame-ancestors 'none'; base-uri 'none'";

   using Pairs = std::vector<std::pair<std::string, std::string>>;
   for (const auto& [path, script] : Pairs{{"/", "/how.js"},
                                           {"/ready", "/ready.js"},
                                           {"/?app=homepage&path=%2F", "/how.js"},
                                           {"/ready?ticket=abc", "/ready.js"}})
   {
      INFO(path);
      auto reply = get(path);
      CHECK(reply.status == HttpStatus::ok);
      CHECK(reply.contentType == "text/html");
      CHECK(headerOf(reply, "content-security-policy") == policy);
      CHECK(headerOf(reply, "referrer-policy") == "no-referrer");
      CHECK(headerOf(reply, "cache-control") == "no-cache");
      auto text = textOf(reply);
      CHECK(text.starts_with("<!doctype html>"));
      CHECK(text.find("src=\"" + script + "\"") != std::string::npos);
      CHECK(text.find("href=\"/signup.css\"") != std::string::npos);
   }
   for (const auto& [path, type] : Pairs{{"/how.js", "text/javascript"},
                                         {"/ready.js", "text/javascript"},
                                         {"/common.js", "text/javascript"},
                                         {"/signup.css", "text/css"}})
   {
      INFO(path);
      auto reply = get(path);
      CHECK(reply.status == HttpStatus::ok);
      CHECK(reply.contentType == type);
      CHECK(headerOf(reply, "referrer-policy") == "no-referrer");
      CHECK(headerOf(reply, "cache-control") == "no-cache");
      CHECK(reply.body.size() > 100);
   }
   // The scripts ask what the service answers.
   {
      CHECK(textOf(get("/how.js")).find("\"/begin\"") != std::string::npos);
      auto text = textOf(get("/ready.js"));
      CHECK(text.find("\"/ticket/info\"") != std::string::npos);
      CHECK(text.find("\"/invite\"") != std::string::npos);
      // The page that asks for the invite sends the key's fingerprint and
      // the sealed key, and never the link's secret.
      CHECK(text.find("{ ticket, fingerprint: key.fingerprint, sealed: key.sealed }") !=
            std::string::npos);
   }
   CHECK(get("/other.js").status == HttpStatus::notFound);
   CHECK(get("/ready.html").status == HttpStatus::notFound);
   // What made accounts here is gone: the name page, and the routes that
   // took an account's keys.
   CHECK(get("/name").status == HttpStatus::notFound);
   CHECK(get("/name.js").status == HttpStatus::notFound);
   for (const std::string gone : {"/create", "/finalise", "/ticket"})
   {
      INFO(gone);
      auto guest = TestGuest::login(f.t);
      CHECK(f.as(guest).post<HttpReply>(gone, RawJson{"{}"}).status == HttpStatus::notFound);
   }
}

TEST_CASE("x-signup: a sign-up begun on the service's own page")
{
   Fixture f;

   // The first request: no session; the development provider has no page
   // and answers at once. The ticket is issued to this browser.
   auto reply = f.begin("dev");
   REQUIRE(reply.status == HttpStatus::ok);
   CHECK(headerOf(reply, "set-cookie").starts_with("__Host-SIGNUP-T-"));
   CHECK(headerOf(reply, "cache-control") == "no-store");
   CHECK(headerOf(reply, "access-control-allow-origin").empty());
   auto begun = psio::from_ijson<BeginReply>(textOf(reply));
   CHECK(begun.ticket.size() == 43);
   CHECK(!begun.url);

   auto info = f.infoOf(begun.ticket);
   CHECK(info.state == "verified");
   CHECK(info.handle == "developer");
   CHECK(info.provider == "Development sign-in (no identity check)");

   // Only the service's own pages ask.
   Key k;
   for (const std::string origin :
        {"", "https://vault.psibase.io", "https://supervisor.psibase.io", "https://psibase.io",
         "https://invite.psibase.io", "http://x-signup.psibase.io",
         "https://x-signup.psibase.io:8080", "https://x-signup.psibase.io.evil.example"})
   {
      INFO(origin);
      CHECK(f.own("/begin", R"({"provider":"dev"})", origin).status == HttpStatus::forbidden);
      CHECK(f.own("/ticket/info", f.ticketBody(begun.ticket), origin).status ==
            HttpStatus::forbidden);
      CHECK(f.own("/invite", f.inviteBody(begun.ticket, k), origin).status ==
            HttpStatus::forbidden);
   }

   // What is no way this node offers, and what is no request
   CHECK(f.begin("nobody").status == HttpStatus::notFound);
   CHECK(f.own("/begin", "nonsense").status == HttpStatus::badRequest);

   // A ticket that is not known
   CHECK(f.info(std::string(43, 'A')).status == HttpStatus::notFound);
   CHECK(f.info("abc").status == HttpStatus::notFound);
   CHECK(f.own("/ticket/info", "{}").status == HttpStatus::badRequest);
   CHECK(codeOf(f.invite(std::string(43, 'A'), k)) == "ticket-unknown");

   // What is no invite's key
   for (const std::string body :
        {f.ticketBody(begun.ticket),
         std::format(R"({{"ticket":"{}","fingerprint":"abc","sealed":"{}"}})", begun.ticket,
                     std::string(180, 'A')),
         std::format(R"({{"ticket":"{}","fingerprint":"{}","sealed":"short"}})", begun.ticket,
                     Fixture::fingerprintOf(k)),
         std::format(R"({{"ticket":"{}","fingerprint":"{}","sealed":"{}"}})", begun.ticket,
                     Fixture::fingerprintOf(k), std::string(180, '<')),
         std::string{"nonsense"}})
   {
      INFO(body);
      CHECK(f.own("/invite", body).status == HttpStatus::badRequest);
   }

   // THIS NETWORK BILLS IN NO TOKEN, and its inviting account does not
   // exist: the first page is told the node is not inviting, and no invite
   // is made, in words.
   CHECK(!f.status().open);
   {
      auto asked = f.invite(begun.ticket, k);
      CHECK(asked.status == HttpStatus::serviceUnavailable);
      auto said = saidBy(asked);
      CHECK(said.code == "closed");
      CHECK(said.error == "This network isn't inviting new accounts right now.");
   }

   // A node that has stopped inviting begins none.
   f.configureProvider(false);
   reply = f.begin("dev");
   CHECK(reply.status == HttpStatus::forbidden);
   CHECK(errorOf(reply).find("isn't inviting new accounts") != std::string::npos);
   // What was begun can still be asked about.
   CHECK(f.infoOf(begun.ticket).state == "verified");
}

// THE FAULT THIS HOLDS OFF: on a network with no invite service, a node that
// is set to invite and whose inviting account is there with the node's key
// tries to make an invite all the same, or answers the visitor in the words
// of a node that is not inviting, when the node is in order and it is the
// network that has none to give.
TEST_CASE("x-signup: a node set to invite on a network with no invite service says it has none")
{
   Fixture f;

   // What an operator does: the inviting account, with the key the node
   // signs as it with. The node is in order from then on.
   auto                 info = f.t.http(XSignup::service).get<InviterInfo>("/inviter");
   SubjectPublicKeyInfo key{AuthSig::parseSubjectPublicKeyInfo(info.key)};
   f.nextBlock();
   f.t.addAccount(inviter, key);
   REQUIRE(f.t.http(XSignup::service).get<InviterInfo>("/inviter").ready);

   auto begun = f.begun("dev");
   REQUIRE(f.infoOf(begun.ticket).state == "verified");

   // The first page is told nothing is open, and the request for an invite
   // is answered in words about the network, not about the node.
   CHECK(!f.status().open);
   Key  k;
   auto asked = f.invite(begun.ticket, k);
   CHECK(asked.status == HttpStatus::serviceUnavailable);
   auto said = saidBy(asked);
   CHECK(said.code == "closed");
   CHECK(said.error == "This network has no invites to give.");
}

namespace
{
   // GET /secrets, and what of GET /status says why sign-up is not open
   struct SecretState
   {
      std::string name;
      std::string label;
      bool        secret_set;
      PSIO_REFLECT(SecretState, name, label, secret_set)
   };
   struct Secrets
   {
      std::vector<SecretState> secrets;
      bool                     vault_unlocked;
      PSIO_REFLECT(Secrets, secrets, vault_unlocked)
   };
   struct Why
   {
      bool        open;
      std::string why;
      PSIO_REFLECT(Why, open, why)
   };
}  // namespace

TEST_CASE("x-signup: a provider's secret is the node's vault's, and without it the provider is not offered")
{
   Fixture f;
   auto    offered = [&]
   {
      for (const auto& p : f.status().providers)
         if (p.name == "x")
            return true;
      return false;
   };
   auto secrets = [&] { return f.t.http(XSignup::service).get<Secrets>("/secrets"); };

   // A provider with every setting and no secret in the vault: not
   // offered, and a sign-up cannot be begun with it. (The fault: a
   // provider used with no secret, or with one from anywhere else.)
   f.configure(R"("open":true,"dev_provider":true,"providers":[{"name":"x","client_id":"cid"}])");
   CHECK(!offered());
   CHECK(f.begin("x").status != HttpStatus::ok);
   {
      auto view = secrets();
      REQUIRE(view.secrets.size() == 1);
      CHECK(view.secrets[0].label == "x-signup.x");
      CHECK(!view.secrets[0].secret_set);
      CHECK(view.vault_unlocked);
   }

   // A secret written into the configuration is not one: it is not kept,
   // not said back, and the provider is still not offered. (The fault: the
   // configuration taken as a second place for the secret.)
   {
      auto reply = f.t.http(XSignup::service)
                       .put<HttpReply>(
                           "/config",
                           RawJson{R"({"inviter":"signupsvc","open":true,"dev_provider":true,)"
                                   R"("providers":[{"name":"x","client_id":"cid",)"
                                   R"("client_secret":"in-the-config"}]})"});
      if (reply.status == HttpStatus::ok)
      {
         auto back = textOf(f.t.http(XSignup::service).get<HttpReply>("/config"));
         CHECK(back.find("in-the-config") == std::string::npos);
         CHECK(back.find("client_secret") == std::string::npos);
      }
      CHECK(!offered());
      f.configure(R"("open":true,"dev_provider":true,"providers":[{"name":"x","client_id":"cid"}])");
   }

   // Set in the vault under the service's name for the provider: offered
   f.t.setVaultSecret("x-signup.x", "sec");
   CHECK(offered());
   CHECK(secrets().secrets[0].secret_set);
   CHECK(f.begin("x").status == HttpStatus::ok);
   // Under another service's name it is not this service's
   f.t.setVaultSecret("x-signup.x", "");
   f.t.setVaultSecret("x-other.x", "sec");
   CHECK(!offered());
   f.t.setVaultSecret("x-signup.x", "sec");
   REQUIRE(offered());

   // A LOCKED VAULT (a node that restarted, until its admin signs in): the
   // provider is not offered, a sign-up is not begun, and the visitor is
   // told why. (The faults: the secret or the key kept by the service
   // across a lock; "closed" said with no reason.)
   f.t.lockVault();
   CHECK(!offered());
   {
      auto reply = f.begin("x");
      CHECK(reply.status == HttpStatus::serviceUnavailable);
      CHECK(textOf(reply).find("waiting for its administrator to sign in") != std::string::npos);
      reply = f.begin("dev");
      CHECK(reply.status == HttpStatus::serviceUnavailable);
   }
   f.t.unlockVault();
   CHECK(offered());
}

TEST_CASE("x-signup: the inviting account's key is the vault's, and a locked vault closes sign-up in words")
{
   Fixture f{true};
   auto status = [&] { return f.t.http(XSignup::service).get<Why>("/status"); };
   // Open: the account exists with the key the vault gave (the fixture
   // made it with the key GET /inviter showed)
   REQUIRE(status().open);
   auto key = f.inviterInfo().key;
   REQUIRE(!key.empty());
   // The same key every time: it is the vault's, not one made per ask
   CHECK(f.inviterInfo().key == key);

   // Locked: not open, and why. (The faults: a key the service kept for
   // itself would leave it open; a bare "closed" would not say why.)
   f.t.lockVault();
   {
      auto now = status();
      CHECK(!now.open);
      CHECK(now.why.find("waiting for its administrator to sign in") != std::string::npos);
   }
   // Unlocked again: the same key, and open again with nothing done to the
   // account
   f.t.unlockVault();
   CHECK(status().open);
   CHECK(f.inviterInfo().key == key);
}

TEST_CASE("x-signup: the ticket rides the provider's round trip")
{
   Fixture f;
   f.configureProvider(true);
   auto stateOf = [](const std::string& url)
   {
      auto pos = url.find("&state=");
      REQUIRE(pos != std::string::npos);
      return url.substr(pos + 7, url.find('&', pos + 7) - pos - 7);
   };
   // The way back from the provider, in a browser that holds `cookie`
   // ("name=value"), or none
   auto callback = [&](const std::string& query, const std::string& cookie = "")
   {
      auto client = f.t.http(XSignup::service);
      if (!cookie.empty())
         client.header("Cookie", cookie);
      return client.get<HttpReply>("/oauth/callback?" + query);
   };
   // A sign-up begun with the provider that has a page: what the page is
   // told, and the cookie the browser is given
   struct Begun
   {
      BeginReply  told;
      std::string cookie;  // "name=value"
      std::string attributes;
   };
   auto begin = [&]
   {
      auto reply = f.begin("x");
      REQUIRE(reply.status == HttpStatus::ok);
      Begun result{psio::from_ijson<BeginReply>(textOf(reply))};
      auto  set = headerOf(reply, "set-cookie");
      auto  end = set.find(';');
      REQUIRE(end != std::string::npos);
      result.cookie     = set.substr(0, end);
      result.attributes = set.substr(end);
      return result;
   };
   const std::string back = "/?provider_error=";

   auto mine  = begin();
   auto begun = mine.told;
   // The browser that begins is given a secret of its own, for this host
   // only, that no script reads, and that comes back with a navigation
   // from the provider's site for the ten minutes the round trip may take.
   CHECK(mine.cookie.starts_with("__Host-SIGNUP-"));
   CHECK(mine.cookie.find('=') == std::string("__Host-SIGNUP-").size() + 8);
   CHECK(mine.cookie.size() == std::string("__Host-SIGNUP-").size() + 8 + 1 + 43);
   CHECK(mine.attributes == "; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=600");
   // The development provider has no round trip, and sets none: only the
   // cookie of its ticket.
   CHECK(cookiesOf(f.begin("dev")).size() == 1);
   CHECK(headerOf(f.begin("dev"), "set-cookie").starts_with("__Host-SIGNUP-T-"));
   // A round trip's answer sets both: its own first, then the ticket's.
   {
      auto set = cookiesOf(f.begin("x"));
      REQUIRE(set.size() == 2);
      CHECK(!set[0].starts_with("__Host-SIGNUP-T-"));
      CHECK(set[1].starts_with("__Host-SIGNUP-T-"));
   }
   REQUIRE(begun.url);
   CHECK(begun.url->starts_with("https://x.com/i/oauth2/authorize?"));
   CHECK(begun.url->find("%2F%2Fx-signup.psibase.io%2Foauth%2Fcallback&") != std::string::npos);
   // Neither the ticket nor the secret is in what the provider is sent.
   CHECK(begun.url->find(begun.ticket) == std::string::npos);
   CHECK(begun.url->find(mine.cookie.substr(mine.cookie.find('=') + 1)) == std::string::npos);
   auto info = f.infoOf(begun.ticket);
   CHECK(info.state == "started");
   CHECK(info.handle.empty());
   CHECK(info.provider.empty());

   // A ticket whose provider step is not complete is given no invite.
   {
      Key  k;
      auto reply = f.invite(begun.ticket, k);
      CHECK(reply.status == HttpStatus::forbidden);
      CHECK(codeOf(reply) == "not-verified");
   }

   // A second sign-up, begun in another tab or another browser, has a
   // cookie of its own beside the first.
   auto other = begin();
   CHECK(other.cookie.substr(0, 22) != mine.cookie.substr(0, 22));
   auto state      = stateOf(*begun.url);
   auto otherState = stateOf(*other.told.url);
   auto nameOf     = [](const std::string& cookie) { return cookie.substr(0, cookie.find('=')); };
   auto valueOf    = [](const std::string& cookie) { return cookie.substr(cookie.find('=') + 1); };

   // The way back in a browser that did not begin: with no cookie, with
   // the other sign-up's, with the other's secret under this one's name.
   // The provider is not asked, the visitor is told, and nothing is spent.
   for (const std::string cookie :
        {std::string{}, other.cookie, nameOf(mine.cookie) + "=" + valueOf(other.cookie),
         nameOf(mine.cookie) + "=", nameOf(mine.cookie) + "=" + std::string(43, 'A')})
   {
      INFO(cookie);
      auto reply = callback("code=abc&state=" + state, cookie);
      CHECK(reply.status == HttpStatus::seeOther);
      CHECK(headerOf(reply, "location") == back + "other-browser");
      CHECK(headerOf(reply, "set-cookie").empty());
      reply = callback("error=access_denied&state=" + state, cookie);
      CHECK(headerOf(reply, "location") == back + "other-browser");
   }
   CHECK(f.infoOf(begun.ticket).state == "started");

   // The browser that began still completes its round trip. Here the
   // visitor said no at the provider: back to the first page, and the
   // cookie is cleared.
   auto reply = callback("error=access_denied&state=" + state, mine.cookie + "; " + other.cookie);
   CHECK(reply.status == HttpStatus::seeOther);
   CHECK(headerOf(reply, "location") == back + "cancelled");
   CHECK(headerOf(reply, "referrer-policy") == "no-referrer");
   CHECK(headerOf(reply, "set-cookie") ==
         nameOf(mine.cookie) + "=; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=0");
   // The round trip is over: its state is good once, and coming here
   // again goes to the first page.
   reply = callback("code=abc&state=" + state, mine.cookie);
   CHECK(reply.status == HttpStatus::seeOther);
   CHECK(headerOf(reply, "location") == back + "unknown");
   // ... which another browser is still not told apart from any other.
   CHECK(headerOf(callback("code=abc&state=" + state), "location") == back + "other-browser");
   CHECK(f.infoOf(begun.ticket).state == "started");

   // The other sign-up is untouched by all of that, and ends by itself.
   reply = callback("error=access_denied&state=" + otherState, other.cookie);
   CHECK(headerOf(reply, "location") == back + "cancelled");
   CHECK(headerOf(reply, "set-cookie").starts_with(nameOf(other.cookie) + "=;"));

   // A state nobody was given: the first page.
   reply = callback("code=abc&state=" + std::string(64, 'a'));
   CHECK(reply.status == HttpStatus::seeOther);
   CHECK(headerOf(reply, "location") == "/?provider_error=unknown");
   reply = callback("code=abc", mine.cookie);
   CHECK(headerOf(reply, "location") == "/?provider_error=unknown");

   // The sign-in page's own round trip (a recovery) is as it was: its
   // state comes back to the sign-in page.
   {
      auto guest = TestGuest::login(f.t);
      auto start = f.as(guest).post<StartReply>(
          "/oauth/start", StartRequest{.provider = "x",
                                       .browser  = std::string(64, 'b'),
                                       .purpose  = "recover",
                                       .account  = AccountNumber{"somebody1"}});
      reply = callback("code=abc&state=" + stateOf(start.url));
      CHECK(reply.status == HttpStatus::found);
      CHECK(headerOf(reply, "location").find("sign-in.html?step=account&state=") !=
            std::string::npos);
      // ... and coming again with it is answered as that flow always did.
      reply = callback("code=abc&state=" + stateOf(start.url));
      CHECK(reply.status == HttpStatus::found);
      CHECK(headerOf(reply, "location").find("sign-in.html?step=account&provider_error=expired") !=
            std::string::npos);
   }
}

TEST_CASE("x-signup: a ticket counts only in the browser it was issued to")
{
   Fixture f{true};
   Key     inviteKey;
   auto    nameOf  = [](const std::string& cookie) { return cookie.substr(0, cookie.find('=')); };
   auto    valueOf = [](const std::string& cookie) { return cookie.substr(cookie.find('=') + 1); };
   auto    page    = [&](const std::string& ticket, const std::string& cookie)
   {
      auto client = f.t.http(XSignup::service);
      if (!cookie.empty())
         client.header("Cookie", cookie);
      return client.get<HttpReply>("/ready?ticket=" + ticket);
   };
   const std::string attributes = "; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=3600";

   // The ticket comes with a secret of its own, for this host only, that
   // no script reads, for as long as the ticket lives. Its name comes from
   // the ticket; the secret is in the cookie and nowhere else.
   auto reply = f.begin("dev");
   REQUIRE(reply.status == HttpStatus::ok);
   auto mine = psio::from_ijson<BeginReply>(textOf(reply));
   auto set  = cookiesOf(reply);
   REQUIRE(set.size() == 1);
   auto mineCookie = set[0].substr(0, set[0].find(';'));
   CHECK(nameOf(mineCookie) == Fixture::ticketCookieName(mine.ticket));
   CHECK(nameOf(mineCookie).size() == std::string("__Host-SIGNUP-T-").size() + 8);
   CHECK(valueOf(mineCookie).size() == 43);
   CHECK(set[0].substr(mineCookie.size()) == attributes);
   CHECK(textOf(reply).find(valueOf(mineCookie)) == std::string::npos);
   CHECK(f.cookieOf(mine.ticket) == mineCookie);

   // Somebody else's sign-up, verified as them, whose ticket this browser
   // is handed in a link: this browser holds its own cookie, not that one.
   reply            = f.begin("dev");
   auto theirs      = psio::from_ijson<BeginReply>(textOf(reply));
   auto theirCookie = f.cookieOf(theirs.ticket);
   REQUIRE(!theirCookie.empty());
   CHECK(nameOf(theirCookie) != nameOf(mineCookie));
   CHECK(valueOf(theirCookie) != valueOf(mineCookie));

   const std::string back = "/?provider_error=other-browser";
   for (const std::string cookie :
        {std::string{}, mineCookie, nameOf(theirCookie) + "=" + valueOf(mineCookie),
         nameOf(theirCookie) + "=", nameOf(theirCookie) + "=" + std::string(43, 'A'),
         nameOf(mineCookie) + "=" + valueOf(theirCookie)})
   {
      INFO(cookie);
      // The page that asks for the invite: the first page instead, which says so.
      auto shown = page(theirs.ticket, cookie);
      CHECK(shown.status == HttpStatus::seeOther);
      CHECK(headerOf(shown, "location") == back);
      CHECK(cookiesOf(shown).empty());
      CHECK(shown.body.empty());
      // What that page asks: nothing of the ticket.
      auto told = f.own("/ticket/info", f.ticketBody(theirs.ticket), ownOrigin, cookie);
      CHECK(told.status == HttpStatus::forbidden);
      auto said = saidBy(told);
      CHECK(said.code == "other-browser");
      CHECK(said.error.find("another browser") != std::string::npos);
      CHECK(textOf(told).find("developer") == std::string::npos);
      CHECK(cookiesOf(told).empty());
      // NO INVITE, and the ticket is not touched: the identity's one
      // invite does not go to whoever was handed the ticket.
      auto pending =
          f.t.asyncHttp(f.ownRequest("/invite", f.inviteBody(theirs.ticket, inviteKey), ownOrigin, cookie));
      auto answer = pending.poll();
      REQUIRE(answer.has_value());
      CHECK(answer->status == HttpStatus::forbidden);
      CHECK(codeOf(*answer) == "other-browser");
      CHECK(cookiesOf(*answer).empty());
   }
   CHECK(f.inviterInfo().made_total == 0);

   // In the browser it was issued to, each step is taken, and sets the
   // cookie again, unchanged, for the time the ticket has left.
   auto shown = page(theirs.ticket, theirCookie);
   CHECK(shown.status == HttpStatus::ok);
   CHECK(shown.contentType == "text/html");
   CHECK(cookiesOf(shown) == std::vector{theirCookie + attributes});
   CHECK(textOf(shown).find(valueOf(theirCookie)) == std::string::npos);
   // (Among the cookies of other sign-ups, as a browser sends them.)
   CHECK(page(theirs.ticket, mineCookie + "; " + theirCookie).status == HttpStatus::ok);
   auto told = f.info(theirs.ticket);
   CHECK(told.status == HttpStatus::ok);
   CHECK(cookiesOf(told) == std::vector{theirCookie + attributes});
   CHECK(textOf(told).find(valueOf(theirCookie)) == std::string::npos);
   CHECK(f.infoOf(theirs.ticket).state == "verified");
   auto made = f.invite(theirs.ticket, inviteKey);
   CHECK(made.status == HttpStatus::ok);
   CHECK(f.inviterInfo().made_total == 1);
   // The cookie is kept when the invite exists: asking again is answered.
   {
      auto pending = f.t.asyncHttp(f.ownRequest("/invite", f.inviteBody(theirs.ticket, inviteKey)));
      auto answer  = pending.poll();
      REQUIRE(answer.has_value());
      CHECK(answer->status == HttpStatus::ok);
      CHECK(cookiesOf(*answer) == std::vector{theirCookie + attributes});
   }
   CHECK(page(theirs.ticket, theirCookie).status == HttpStatus::ok);
   CHECK(page(theirs.ticket, "").status == HttpStatus::seeOther);

   // A ticket nobody was given, or no ticket: the page, which says so.
   CHECK(page(std::string(43, 'A'), "").status == HttpStatus::ok);
   CHECK(page("abc", "").status == HttpStatus::ok);
   CHECK(cookiesOf(page(std::string(43, 'A'), mineCookie)).empty());
}

TEST_CASE("x-signup: tickets whose provider step is not complete are bounded")
{
   Fixture f;
   f.configureProvider(true);
   // As many as may be kept, and one more.
   auto first  = f.begun("x").ticket;
   auto second = f.begun("x").ticket;
   for (int i = 2; i < 4096; ++i)
      REQUIRE(f.begin("x").status == HttpStatus::ok);
   auto last = f.begun("x").ticket;
   // The one that would have expired first made room.
   CHECK(f.info(first).status == HttpStatus::notFound);
   CHECK(f.infoOf(second).state == "started");
   CHECK(f.infoOf(last).state == "started");
   // A ticket that is verified does not count: the development provider's
   // are, and the unverified ones stay.
   CHECK(f.infoOf(f.begun("dev").ticket).state == "verified");
   CHECK(f.infoOf(second).state == "started");
}

namespace
{
   struct Arrival
   {
      std::optional<std::string> next;
      PSIO_REFLECT(Arrival, next)
   };
   const std::string inviteOrigin = "https://invite.psibase.io";

   // Text as a JSON string
   std::string quoted(std::string_view text)
   {
      std::string out = "\"";
      for (unsigned char c : text)
         if (c == '"' || c == '\\')
            out += std::string{'\\'} + static_cast<char>(c);
         else if (c < 0x20)
            out += std::format("\\u{:04x}", c);
         else
            out += static_cast<char>(c);
      return out + "\"";
   }

   // A query value read out of an address, once
   std::string decoded(std::string_view text)
   {
      auto        digit = [](char c) { return c <= '9' ? c - '0' : (c | 0x20) - 'a' + 10; };
      std::string out;
      for (std::size_t i = 0; i < text.size(); ++i)
         if (text[i] == '%' && i + 2 < text.size())
         {
            out += static_cast<char>(digit(text[i + 1]) * 16 + digit(text[i + 2]));
            i += 2;
         }
         else
            out += text[i];
      return out;
   }

   // A sign-up begun with a destination, as far as its invite
   struct Carried
   {
      std::string ticket;
      Invited     invite;
   };
   Carried carry(Fixture& f, const std::optional<std::string>& next)
   {
      auto reply = f.own("/begin", next ? R"({"provider":"dev","next":)" + quoted(*next) + "}"
                                        : std::string{R"({"provider":"dev"})"});
      INFO(textOf(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      auto ticket = psio::from_ijson<BeginReply>(textOf(reply)).ticket;
      Key  key;
      // Whatever it was begun with, the sign-up has its invite.
      return {ticket, f.invited(ticket, key)};
   }

   // What the invite's page is told for an invite's arrival
   HttpReply arrival(Fixture&           f,
                     const std::string& address,
                     const std::string& cookie,
                     const std::string& origin = inviteOrigin)
   {
      HttpRequestBuilder builder{XSignup::service};
      if (!origin.empty())
         builder.header("Origin", origin);
      if (!cookie.empty())
         builder.header("Cookie", cookie);
      return f.t.http(builder.get("/arrival?invite=" + address));
   }
   std::optional<std::string> nextOf(Fixture& f, const Carried& made)
   {
      auto reply = arrival(f, made.invite.address, f.cookieOf(made.ticket));
      INFO(textOf(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      REQUIRE(reply.contentType == "application/json");
      return psio::from_ijson<Arrival>(textOf(reply)).next;
   }
}  // namespace

TEST_CASE("x-signup: where the visitor was going is carried from the first request to the arrival")
{
   Fixture f{true};
   f.configure(R"("open":true,"dev_provider":true,"max_per_day":1000,"gift":"1","fuel":"1")");

   // A destination: an app's name, `/`, a page. It comes back as ONE query
   // value, and reading that value out of an address once gives the text.
   {
      auto made = carry(f, "chat/a b?c=d&e%");
      auto next = nextOf(f, made);
      REQUIRE(next.has_value());
      CHECK(*next == "chat/a%20b%3Fc%3Dd%26e%25");
   }
   const std::string good[] = {
       "chat/",
       "tokens/pending",
       "x-admin/",
       "chat/room 5/\xc3\xbcn\xc3\xaf\xc2\xa9\xc3\xb8""d\xc3\xa9/\xe6\x97\xa5\xe6\x9c\xac\xe8\xaa\x9e/\xf0\x9f\x98\x80?a=1&b=2&c=100%&d=%41%2F%25&e=x:y;z,+'\"<>[]{}|^`",
       "a-b-c9/.hidden/a..b/...?next=other/..&u=../x",
       "chat/" + std::string(507, 'p'),
   };
   for (const auto& text : good)
   {
      INFO(text);
      auto next = nextOf(f, carry(f, text));
      REQUIRE(next.has_value());
      CHECK(decoded(*next) == text);
      // One value: nothing in it ends the value or starts another.
      CHECK(next->find_first_not_of("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"
                                    "0123456789-._~/%") == std::string::npos);
   }

   // Anything else is no destination: it is dropped, nothing is said, and
   // the sign-up has its invite all the same (`carry` requires it).
   const std::string refused[] = {
       "",
       "chat",
       "/chat/room",
       "https://evil.example/x",
       "javascript:alert(1)/",
       "//evil.example/x",
       "chat//evil.example",
       "chat/a//b",
       "evil.example/x",
       "chat:8080/x",
       "chat.evil.example:443/x",
       "user@chat/x",
       "chat/user@evil.example",
       "chat/a\\b",
       "chat\\/a",
       "\\\\evil.example/x",
       "chat/../other",
       "chat/a/..",
       "chat/a/../b?c",
       "chat/%2e%2e/b",
       "chat/.%2E/b",
       "chat/a\nb",
       "chat/a\tb",
       std::string{"chat/a\0b", 8},
       "chat/a\x7f",
       "chat/a\xc2\x85",
       "Chat/a",
       "CHAT/a",
       "9chat/a",
       "-chat/a",
       "ch_at/a",
       "ch at/a",
       "anamethatismuchtoolongforanaccount/a",
       "chat/" + std::string(508, 'p'),
       "chat/" + std::string(2000, 'p'),
   };
   for (const auto& text : refused)
   {
      INFO(text);
      CHECK(!nextOf(f, carry(f, text)).has_value());
   }
   // Bytes that are not text at all are not a request of this host's pages
   // (a browser writes none): refused whole, as any body that is not JSON.
   for (const std::string& bytes :
        std::vector<std::string>{"chat/\xff\xfe", "chat/\xed\xa0\x80", "chat/\xc0\xaf"})
   {
      INFO(bytes);
      auto reply = f.own("/begin", R"({"provider":"dev","next":)" + quoted(bytes) + "}");
      CHECK(reply.status == HttpStatus::badRequest);
      CHECK(cookiesOf(reply).empty());
   }
   // No destination named, or one that is not text: none carried.
   CHECK(!nextOf(f, carry(f, std::nullopt)).has_value());
   {
      auto reply = f.own("/begin", R"({"provider":"dev","next":null})");
      CHECK(reply.status == HttpStatus::ok);
   }

   // WHO IS TOLD. The invite's own page, in the browser that began the
   // sign-up the invite was made for; nobody else, and nothing by what an
   // address says.
   auto mine   = carry(f, "chat/room");
   auto theirs = carry(f, "tokens/pending");
   auto cookie = f.cookieOf(mine.ticket);
   {
      auto reply = arrival(f, mine.invite.address, cookie);
      CHECK(headerOf(reply, "Access-Control-Allow-Origin") == inviteOrigin);
      CHECK(headerOf(reply, "Access-Control-Allow-Credentials") == "true");
      CHECK(headerOf(reply, "Cache-Control") == "no-store");
      CHECK(psio::from_ijson<Arrival>(textOf(reply)).next == std::optional<std::string>{"chat/room"});
   }
   // As a browser sends that request: with its labels for a page of
   // another host of the site that asks across origins, and with whatever
   // else it holds for this host, a session's cookie among it. Neither is
   // read on this road: it goes by the page that asks and by the sign-up's
   // own cookie, and is answered before any session is looked at (a session
   // cookie with a request that names another origin is nobody's,
   // gofractally/psibase#3386; this road asks nobody's session).
   {
      HttpRequestBuilder builder{XSignup::service};
      builder.header("Origin", inviteOrigin);
      builder.header("Sec-Fetch-Site", "same-site");
      builder.header("Sec-Fetch-Mode", "cors");
      builder.header("Sec-Fetch-Dest", "empty");
      builder.header("Cookie", cookie + "; __Host-SESSION=" + TestGuest::login(f.t).token);
      auto reply = f.t.http(builder.get("/arrival?invite=" + mine.invite.address));
      INFO(textOf(reply));
      CHECK(reply.status == HttpStatus::ok);
      CHECK(headerOf(reply, "Access-Control-Allow-Origin") == inviteOrigin);
      CHECK(headerOf(reply, "Access-Control-Allow-Credentials") == "true");
      CHECK(psio::from_ijson<Arrival>(textOf(reply)).next == std::optional<std::string>{"chat/room"});
   }
   auto told = [&](const std::string& address, const std::string& shown)
   {
      auto reply = arrival(f, address, shown);
      INFO(textOf(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      return psio::from_ijson<Arrival>(textOf(reply)).next;
   };
   // Another browser: no cookie, another sign-up's cookie, a cookie somebody wrote.
   CHECK(!told(mine.invite.address, "").has_value());
   CHECK(!told(mine.invite.address, f.cookieOf(theirs.ticket)).has_value());
   CHECK(!told(mine.invite.address,
               Fixture::ticketCookieName(mine.ticket) + "=" + std::string(43, 'A'))
              .has_value());
   // Another invite's address with this sign-up's cookie: that invite's
   // destination is its own sign-up's, and this cookie is not that one's.
   CHECK(!told(theirs.invite.address, cookie).has_value());
   CHECK(told(theirs.invite.address, cookie + "; " + f.cookieOf(theirs.ticket)) ==
         std::optional<std::string>{"tokens/pending"});
   // An address is the invite's id and no more: nothing appended to it is read.
   for (const std::string& address : std::vector<std::string>{
            "", "0", "zzzzzzzz", "ZZ", "1&next=chat/evil",
            mine.invite.address + "%26next%3Devil/x", mine.invite.address + "&next=evil/x"})
   {
      INFO(address);
      auto next = told(address, cookie);
      CHECK((!next || *next == "chat/room"));
   }
   // Asked by any page but the invite's: refused, and that page is not let read it.
   for (std::string origin : {"", "https://x-signup.psibase.io", "https://evil.psibase.io",
                              "https://invite.psibase.io.evil.example", "http://invite.psibase.io"})
   {
      INFO(origin);
      auto reply = arrival(f, mine.invite.address, cookie, origin);
      CHECK(reply.status == HttpStatus::forbidden);
      CHECK(headerOf(reply, "Access-Control-Allow-Origin").empty());
      CHECK(textOf(reply).find("chat/room") == std::string::npos);
   }

   // CHECKED AGAIN AS IT LEAVES: what is stored is not believed for being
   // stored. The ticket's row, changed underneath the service to something
   // that is no destination, gives none.
   auto key = std::tuple{XSignup::service, std::uint16_t{6}, std::uint8_t{0}, mine.ticket};
   auto row = f.t.kvGet<SignupTicket>(DbId::subjective, key);
   REQUIRE(row.has_value());
   CHECK(row->next == "chat/room");
   for (const std::string& bad : std::vector<std::string>{
            "https://evil.example/x", "//evil.example/x", "chat/../x", "chat/a#b", "chat/a\\b",
            "chat/user@evil", "chat/" + std::string(600, 'p')})
   {
      INFO(bad);
      row->next = bad;
      f.t.kvPut(DbId::subjective, key, *row);
      CHECK(!told(mine.invite.address, cookie).has_value());
   }
   row->next = "chat/other room";
   f.t.kvPut(DbId::subjective, key, *row);
   CHECK(told(mine.invite.address, cookie) == std::optional<std::string>{"chat/other%20room"});
}

// A FRAGMENT IS CUT OFF, and what is before it is the destination. A
// fragment never leaves a browser in a request, so a destination loses
// nothing by it; the rest is held to every rule as before.
TEST_CASE("x-signup: a destination's fragment is cut off and the rest is carried")
{
   Fixture f{true};
   f.configure(R"("open":true,"dev_provider":true,"max_per_day":1000,"gift":"1","fuel":"1")");

   // Fault caught: a `#` anywhere refuses the whole value, so a link to a
   // page with a query and a fragment arrives nowhere.
   {
      auto next = nextOf(f, carry(f, "home/@exchange/x?y=1#z"));
      REQUIRE(next.has_value());
      CHECK(*next == "home/%40exchange/x%3Fy%3D1");
      CHECK(decoded(*next) == "home/@exchange/x?y=1");
   }
   // THE DOCK'S ADDRESS OF AN APP'S PAGE is `home/@<app>/<page>`: an `@`
   // that begins a segment of the path is part of a page. Fault caught: any
   // `@` refuses the value, so no page in the dock is a destination. One
   // anywhere else (`user@host`, in the query) is refused as before.
   CHECK(nextOf(f, carry(f, "home/@exchange/x")) ==
         std::optional<std::string>{"home/%40exchange/x"});
   for (const std::string& text : std::vector<std::string>{
            "chat/user@evil.example", "chat/a@", "chat/@a@b", "user@chat/x", "@chat/x",
            "chat/x?u=/@a", "chat/x?@a"})
   {
      INFO(text);
      CHECK(!nextOf(f, carry(f, text)).has_value());
   }

   // Fault caught: the cut is made at the last `#`, or the fragment is kept.
   CHECK(nextOf(f, carry(f, "chat/a#b#c")) == std::optional<std::string>{"chat/a"});
   CHECK(nextOf(f, carry(f, "chat/a?b#c")) == std::optional<std::string>{"chat/a%3Fb"});
   CHECK(nextOf(f, carry(f, "chat/#")) == std::optional<std::string>{"chat/"});

   // Fault caught: what is left of an app alone is taken for a destination.
   // An app's name with no `/` is none today (`chat`), so `home#z` is none.
   CHECK(!nextOf(f, carry(f, "home#z")).has_value());
   CHECK(!nextOf(f, carry(f, "#home/x")).has_value());

   // Fault caught: the text is percent decoded a second time before the
   // cut. A `#` written `%23` in the text (`%2523` in an address) is three
   // characters of the page, carried as they are.
   {
      auto next = nextOf(f, carry(f, "home/x%23z"));
      REQUIRE(next.has_value());
      CHECK(*next == "home/x%2523z");
      CHECK(decoded(*next) == "home/x%23z");
   }

   // Fault caught: the cut comes before the other rules are asked of the
   // rest, and so lets by what they refuse; or a fragment hides the length.
   for (const std::string& text : std::vector<std::string>{
            "https://evil.example/x#y", "//evil.example/x#y", "chat/../other#y", "chat/a\\b#y",
            "chat/user@evil.example#y", "chat/a//b#y", "chat/" + std::string(508, 'p') + "#y"})
   {
      INFO(text);
      CHECK(!nextOf(f, carry(f, text)).has_value());
   }
   // (The fragment is not counted: 512 bytes of destination, and a fragment after.)
   {
      auto text = "chat/" + std::string(507, 'p');
      CHECK(nextOf(f, carry(f, text + "#" + std::string(100, 'f'))) == std::optional<std::string>{text});
   }
}

namespace
{
   // What GET /inviter says the inviting account holds
   struct InviterFunds
   {
      AccountNumber                account;
      bool                         ready;
      std::uint64_t                made_total;
      std::optional<std::string>   balance;
      std::optional<std::string>   deposit;
      std::optional<std::string>   fuel;
      std::optional<std::string>   invite_cost;
      std::optional<std::string>   unit;
      std::optional<std::uint64_t> covers;
      PSIO_REFLECT(InviterFunds, account, ready, made_total, balance, deposit, fuel, invite_cost, unit, covers)
   };

   // A decimal of the network's token (four places) in its smallest unit
   std::uint64_t unitsIn(const std::optional<std::string>& said)
   {
      REQUIRE(said.has_value());
      auto          point = said->find('.');
      std::uint64_t whole = std::stoull(said->substr(0, point));
      std::string   rest  = point == std::string::npos ? "" : said->substr(point + 1);
      REQUIRE(rest.size() <= 4);
      rest.resize(4, '0');
      return whole * psi + std::stoull(rest);
   }
}  // namespace

TEST_CASE("x-signup: the operator is told what the inviting account holds and how many invites that funds")
{
   Fixture f{true};
   f.configure(R"("open":true,"dev_provider":true,"gift":"2.5","fuel":"7")");
   auto funds = [&] { return f.t.http(XSignup::service).get<InviterFunds>("/inviter"); };

   // What the invite service takes for an invite beyond what it gives
   auto reserve = f.t.from(producer).to<Invite>().getGiftCost().returnVal().value;
   REQUIRE(reserve > 0);
   const std::uint64_t each = 2 * psi + psi / 2 + 7 * psi + reserve;

   // As the fixture left it: all of what it was sent is in its balance,
   // nothing in its deposit, and its fuel is what it was sent less what
   // accepting the token cost.
   auto before = funds();
   CHECK(before.ready);
   CHECK(before.unit == std::optional<std::string>{f.tokenLabel()});
   CHECK(unitsIn(before.balance) == 100000 * psi);
   CHECK(unitsIn(before.deposit) == 0);
   CHECK(unitsIn(before.fuel) > 0);
   CHECK(unitsIn(before.fuel) <= 1000 * psi);
   CHECK(unitsIn(before.invite_cost) == each);
   // How many more invites: the least of what the balance with the
   // deposit pays for, and of what the fuel carries (a transaction that
   // makes an invite is reckoned at what the one that uses it is).
   auto covered = [&](const InviterFunds& now)
   {
      return std::min((unitsIn(now.balance) + unitsIn(now.deposit)) / each,
                      unitsIn(now.fuel) / reserve);
   };
   REQUIRE(before.covers.has_value());
   CHECK(*before.covers == covered(before));
   CHECK(*before.covers > 0);

   // After each invite: the balance is lower by exactly what one takes,
   // the deposit is empty again, the fuel is lower by what the
   // transaction cost.
   auto last = before;
   for (int n = 1; n <= 3; ++n)
   {
      Key k;
      (void)f.invited(f.begun("dev").ticket, k);
      f.settle();
      auto now = funds();
      INFO(n);
      CHECK(now.made_total == static_cast<std::uint64_t>(n));
      CHECK(unitsIn(now.balance) == 100000 * psi - n * each);
      CHECK(unitsIn(now.deposit) == 0);
      CHECK(unitsIn(now.fuel) < unitsIn(last.fuel));
      REQUIRE(now.covers.has_value());
      CHECK(*now.covers == covered(now));
      CHECK(*now.covers <= *last.covers);
      last = now;
   }

   // An account that is nearly dry: what it has left pays for two.
   f.configure(std::format(R"("open":true,"dev_provider":true,"gift":"{}","fuel":"7")",
                           (unitsIn(last.balance) - 2 * (7 * psi + reserve)) / (2 * psi) - 1));
   auto low = funds();
   CHECK(low.covers == std::optional<std::uint64_t>{2});
   {
      Key k;
      (void)f.invited(f.begun("dev").ticket, k);
      f.settle();
   }
   CHECK(funds().covers == std::optional<std::uint64_t>{1});

   // A visitor is told none of it.
   {
      HttpRequestBuilder visitor{XSignup::service};
      visitor.header("X-Forwarded-For", "203.0.113.9");
      auto reply = f.t.http(visitor.get("/inviter"));
      CHECK(reply.status == HttpStatus::unauthorized);
      CHECK(textOf(reply).find("balance") == std::string::npos);
   }

   // Before there is an account to ask as, the figures are left out and
   // the rest is said as before.
   Fixture bare;
   auto    none = bare.t.http(XSignup::service).get<InviterFunds>("/inviter");
   CHECK(!none.ready);
   CHECK(!none.balance.has_value());
   CHECK(!none.covers.has_value());
}

// THE FAULT THIS HOLDS OFF (gofractally/psibase#3561): the first page is
// told sign-up is open while the inviting account cannot pay for one invite.
// The visitor goes to a provider and back, and only the request for the
// invite fails: with nothing said before, and nothing a person can act on.
TEST_CASE("x-signup: sign-up is not open while the inviting account cannot pay for an invite")
{
   // A network that bills, with an invite service; a node set to invite;
   // the inviting account there with the node's key. It holds nothing.
   Fixture f{true, false};
   auto    status = [&] { return f.t.http(XSignup::service).get<Why>("/status"); };
   auto    funds  = [&] { return f.t.http(XSignup::service).get<InviterFunds>("/inviter"); };

   // What the operator is told of it: ready, and what it holds pays for no
   // invite.
   {
      auto told = funds();
      REQUIRE(told.ready);
      CHECK(unitsIn(told.balance) == 0);
      CHECK(unitsIn(told.deposit) == 0);
      CHECK(unitsIn(told.fuel) == 0);
      CHECK(told.covers == std::optional<std::uint64_t>{0});
   }

   // THE FIRST PAGE IS TOLD IT IS NOT OPEN, AND WHY, in words for a person.
   {
      auto now = status();
      CHECK(!now.open);
      CHECK(now.why ==
            "Sign-up is not available right now: the account this node invites with cannot pay "
            "for an invite. Ask someone who has an account to invite you, or come back later.");
   }
   // (What an invite would carry is said all the same: the terms are the
   // node's setting, not what the account holds.)
   CHECK(f.status().gift == "100");

   // The operator pays the account: fuel, its acceptance of the token,
   // tokens to give. Open, and no reason is said.
   f.payInviter();
   {
      auto told = funds();
      REQUIRE(told.covers.has_value());
      CHECK(*told.covers > 0);
      auto now = status();
      CHECK(now.open);
      CHECK(now.why.empty());
   }
   // ... and an invite is made.
   Key k;
   CHECK(f.invited(f.begun("dev").ticket, k).id != 0);
}

TEST_CASE("x-signup: the configuration says the callback address a provider is to be given")
{
   // What an operator registers at a sign-in provider (GitHub: "Authorization
   // callback URL") is the address this service gives the provider when a
   // sign-in starts. The admin page shows it, and asks this service for it.
   Fixture f;
   auto    said = [&](bool proxied)
   {
      auto client = f.t.http(XSignup::service);
      if (proxied)
         client.header("X-Forwarded-Proto", "https");
      auto reply = client.get<HttpReply>("/config");
      REQUIRE(reply.status == HttpStatus::ok);
      return psio::from_ijson<psio::json_value>(textOf(reply));
   };
   // (The fault: the page left to build the address itself, with a scheme,
   // a host or a port that is not the one this service sends.)
   {
      auto        config   = said(true);
      const auto* callback = config.find("oauth_callback");
      REQUIRE(callback != nullptr);
      REQUIRE(callback->as_string() != nullptr);
      CHECK(*callback->as_string() == "https://x-signup.psibase.io/oauth/callback");
      // ... beside what was there before
      CHECK(config.find("providers") != nullptr);
      CHECK(config.find("inviter") != nullptr);
   }
   // It is said, not set: a configuration that carries one back is taken,
   // and the address is still the service's own
   {
      auto reply = f.t.http(XSignup::service)
                       .put<HttpReply>("/config",
                                       RawJson{R"({"inviter":"signupsvc","oauth_callback":)"
                                               R"("https://elsewhere.example/oauth/callback"})"});
      CHECK(reply.status == HttpStatus::ok);
      CHECK(*said(true).find("oauth_callback")->as_string() ==
            "https://x-signup.psibase.io/oauth/callback");
   }
}

TEST_CASE("x-signup: a configuration that is not one is refused with the name of what is wrong")
{
   Fixture f;
   auto    put = [&](const std::string& json)
   { return f.t.http(XSignup::service).put<HttpReply>("/config", RawJson{json}); };
   struct Wrong
   {
      std::string json;
      // What the refusal names
      std::vector<std::string> says;
   };
   // (The fault: "That is not a sign-up configuration." and nothing more,
   // to an operator who typed one name wrong.)
   for (const auto& wrong :
        {Wrong{R"({"inviter":"Not An Account!"})", {"`inviter`", "Not An Account!", "account"}},
         Wrong{R"({"inviter":7})", {"`inviter`", "account"}},
         Wrong{R"({"open":"yes"})", {"`open`", "true or false"}},
         Wrong{R"({"dev_provider":1})", {"`dev_provider`", "true or false"}},
         Wrong{R"({"gift":100})", {"`gift`", "amount as text"}},
         Wrong{R"({"max_per_day":-1})", {"`max_per_day`", "whole number"}},
         Wrong{R"({"max_per_day":"many"})", {"`max_per_day`", "whole number"}},
         Wrong{R"({"providers":{"name":"github"}})", {"`providers`", "list"}},
         Wrong{R"({"providers":[{"client_id":"x"}]})", {"`providers`", "`name`"}},
         Wrong{R"({"providers":[{"name":"github","client_id":5}]})", {"`providers`", "`client_id`"}},
         Wrong{R"([1,2])", {"`inviter`", "`providers`"}},
         Wrong{R"(not json)", {"`inviter`", "`providers`"}}})
   {
      INFO(wrong.json);
      auto reply = put(wrong.json);
      CHECK(reply.status == HttpStatus::badRequest);
      auto said = textOf(reply);
      INFO(said);
      for (const auto& part : wrong.says)
         CHECK(said.find(part) != std::string::npos);
   }
   // What an operator sends is never said back whole (a configuration
   // may carry what somebody took for a secret)
   {
      auto reply = put(R"({"open":"yes","providers":[{"name":"x","client_secret":"typed-by-mistake"}]})");
      CHECK(reply.status == HttpStatus::badRequest);
      CHECK(textOf(reply).find("typed-by-mistake") == std::string::npos);
   }
   // A name that is one is taken as before
   CHECK(put(R"({"inviter":"signupsvc"})").status == HttpStatus::ok);
}

// X-SIGNUP'S OWN STATEMENT OF THE INVITE SERVICE, HELD TO THE SERVICE'S
// HEADERS. x-signup is built without the invite service's source: what it
// asks of one is written a second time, in XSignupAsksInvite.hpp, and an
// answer is read as the bytes the service packed. This tree has both, so
// the two are compared here.
namespace
{
   namespace Asks = LocalService::AsksInvite;
   namespace Own  = UserService::InviteNs;

   // What one side packs, read as the other side's record and packed
   // again: the same bytes.
   template <typename To, typename From>
   To readAcross(const From& value)
   {
      std::vector<char> bytes = psio::to_pssz(value);
      To                read  = psio::from_pssz<To>(bytes);
      std::vector<char> again = psio::to_pssz(read);
      CHECK(again == bytes);
      return read;
   }

   template <typename A, typename B>
   void sameGift(const A& a, const B& b)
   {
      CHECK(a.id == b.id);
      CHECK(a.inviter == b.inviter);
      CHECK(a.token == b.token);
      CHECK(a.fuel.value == b.fuel.value);
      CHECK(a.gift.value == b.gift.value);
      CHECK(a.favor == b.favor);
      CHECK(a.expires == b.expires);
      CHECK(int{a.state} == int{b.state});
      CHECK(a.account == b.account);
      CHECK(a.fromHost == b.fromHost);
   }

   template <typename A, typename B>
   void sameInvite(const A& a, const B& b)
   {
      CHECK(a.id == b.id);
      CHECK(a.cid == b.cid);
      CHECK(a.inviter == b.inviter);
      CHECK(a.numAccounts == b.numAccounts);
      CHECK(a.useHooks == b.useHooks);
      CHECK(a.secret == b.secret);
   }
}  // namespace

// THE FAULT THIS HOLDS OFF: one side changes a member, an order or a number
// and the other does not, and x-signup reads an invite's record wrongly, or
// counts with a deposit kind or a limit the invite service does not have.
TEST_CASE("x-signup: what it says an invite service answers is what the invite service answers")
{
   // The account, and the two constants x-signup counts with
   {
      const AccountNumber asksService = Asks::InviteInterface::service;
      const AccountNumber ownService  = Own::Invite::service;
      CHECK(asksService == ownService);
      CHECK(asksService == AccountNumber{"invite"});
      const std::uint8_t asksKind = Asks::InviteInterface::kindDeposit.value;
      const std::uint8_t ownKind  = Own::Invite::kindDeposit.value;
      CHECK(int{asksKind} == int{ownKind});
      const std::uint64_t asksMax = Asks::InviteInterface::favorMax;
      const std::uint64_t ownMax  = Own::Invite::favorMax;
      CHECK(asksMax == ownMax);
   }

   // What became of a gift invite: the four numbers
   {
      const int asksStates[] = {Asks::GiftState::open, Asks::GiftState::used,
                                Asks::GiftState::cancelled, Asks::GiftState::expired};
      const int ownStates[]  = {Own::GiftState::open, Own::GiftState::used,
                                Own::GiftState::cancelled, Own::GiftState::expired};
      for (int i = 0; i < 4; ++i)
      {
         INFO(i);
         CHECK(asksStates[i] == ownStates[i]);
         CHECK(asksStates[i] == i);
      }
   }

   // THE RECORDS, member for member in the same order: each member has a
   // value no other has, so two that changed places are seen.
   {
      Own::GiftRecord own{};
      own.id       = 7;
      own.inviter  = AccountNumber{"alice"};
      own.token    = 3;
      own.fuel     = Quantity{std::uint64_t{11}};
      own.gift     = Quantity{std::uint64_t{13}};
      own.favor    = 17;
      own.expires  = TimePointSec{Seconds{19}};
      own.state    = Own::GiftState::cancelled;
      own.account  = AccountNumber{"bob"};
      own.fromHost = true;
      Asks::GiftRecord asks = readAcross<Asks::GiftRecord>(own);
      sameGift(asks, own);
      Own::GiftRecord back = readAcross<Own::GiftRecord>(asks);
      sameGift(back, own);
   }
   {
      Own::InviteRecord own{};
      own.id          = 5;
      own.cid         = 6;
      own.inviter     = AccountNumber{"alice"};
      own.numAccounts = 2;
      own.useHooks    = true;
      own.secret      = "sealed";
      Asks::InviteRecord asks = readAcross<Asks::InviteRecord>(own);
      sameInvite(asks, own);
      Own::InviteRecord back = readAcross<Own::InviteRecord>(asks);
      sameInvite(back, own);
   }
   {
      Own::InvPayload own{};
      own.fingerprint.push_back(1);
      own.fingerprint.push_back(2);
      own.fingerprint.push_back(3);
      own.secret = "sealed";
      Asks::InvPayload asks = readAcross<Asks::InvPayload>(own);
      CHECK(asks.fingerprint == own.fingerprint);
      CHECK(asks.secret == own.secret);
      Own::InvPayload back = readAcross<Own::InvPayload>(asks);
      CHECK(back.fingerprint == own.fingerprint);
      CHECK(back.secret == own.secret);
   }

   // THE THREE CALLS, answered by the invite service itself: each asked
   // through the service's own header and through x-signup's statement of
   // it, about an invite the node made.
   Fixture f{true};
   Key     key;
   auto    made = f.invited(f.begun("dev").ticket, key);

   auto ownCost  = f.t.from(producer).to<Own::Invite>().getGiftCost().returnVal();
   auto asksCost = f.t.from(producer).to<Asks::InviteInterface>().getGiftCost().returnVal();
   CHECK(asksCost.value == ownCost.value);
   // (Billing is on: an invite keeps something for the transaction that uses it.)
   CHECK(asksCost.value > 0);

   auto ownGift  = f.t.from(producer).to<Own::Invite>().getGift(made.id).returnVal();
   auto asksGift = f.t.from(producer).to<Asks::InviteInterface>().getGift(made.id).returnVal();
   REQUIRE(ownGift.has_value());
   REQUIRE(asksGift.has_value());
   sameGift(*asksGift, *ownGift);
   CHECK(asksGift->id == made.id);
   CHECK(asksGift->inviter == inviter);
   CHECK(asksGift->token == f.token);
   CHECK(asksGift->gift.value == 100 * psi);
   CHECK(asksGift->fuel.value > 0);
   CHECK(int{asksGift->state} == int{Asks::GiftState::open});
   CHECK(asksGift->fromHost);

   auto ownInvite  = f.t.from(producer).to<Own::Invite>().getInvite(made.id).returnVal();
   auto asksInvite = f.t.from(producer).to<Asks::InviteInterface>().getInvite(made.id).returnVal();
   REQUIRE(ownInvite.has_value());
   REQUIRE(asksInvite.has_value());
   sameInvite(*asksInvite, *ownInvite);
   CHECK(asksInvite->id == made.id);
   CHECK(asksInvite->inviter == inviter);

   // An id that never was an invite: nothing, by either statement.
   CHECK(!f.t.from(producer).to<Asks::InviteInterface>().getGift(made.id + 1000).returnVal());
   CHECK(!f.t.from(producer).to<Asks::InviteInterface>().getInvite(made.id + 1000).returnVal());
}

// WHERE NOBODY BILLS (gofractally/psibase#3559). Who bills is `transact`'s
// to say (`getBillingService`), and a default chain of the base system has
// no billing service: `transact` names the null account. This service names
// no billing account of its own. On such a network a node invites all the
// same: its invite carries no fuel and no gift (there is no token to give
// either in), making it takes nothing from the inviting account, and
// nothing is asked of any billing account.
//
// Each case runs on a chain with no billing service (an action sent to the
// account `vserver` would fail its transaction there: that it does not is
// the proof nothing was sent) and on one where the billing service's code
// is installed and `transact` names nobody (the code being there is not its
// billing).
//
// NOT HELD HERE: a billing service under another name than `vserver`. The
// only billing service of this tree answers at that one account (its
// `startBilling` refuses unless `transact` names `vserver`), and no service
// is written here to stand for one. Nor a read of who bills that FAILS: no
// chain of this tree has a `transact` without the read.
//
// (The faults: "the account `vserver` holds code" taken for "this network
// bills", and no invite given where it holds none; terms that need a token
// and a fuel where there is neither; a payment into a deposit, in a token
// there is not, put into the transaction that makes the invite.)
TEST_CASE("x-signup: where nobody bills the node invites with no fuel, no gift and no token, and the account is made")
{
   for (bool codeThere : {false, true})
   {
      INFO((codeThere ? "the billing service's code is there, and transact names nobody"
                      : "no billing service on the chain"));
      Fixture f{Fixture::Unbilled{codeThere}};

      // THE FIRST PAGE: open, with no reason to say; and nothing is said of
      // what an invite carries, there being no token to say it in.
      {
         auto now = f.t.http(XSignup::service).get<Why>("/status");
         CHECK(now.open);
         CHECK(now.why.empty());
         auto told = f.status();
         CHECK(told.inviter == inviter);
         CHECK(told.gift.empty());
         CHECK(told.fuel.empty());
         CHECK(told.unit.empty());
      }
      // The configuration the fixture wrote named no gift: none is kept
      // ("0"), where on a network that bills the default is.
      CHECK(f.t.http(XSignup::service).get<ConfigView>("/config").gift == "0");

      // WHAT THE OPERATOR IS TOLD: the account is ready, and no figure of
      // what it holds or of what an invite takes is given: it takes nothing.
      {
         auto told = f.t.http(XSignup::service).get<InviterFunds>("/inviter");
         CHECK(told.ready);
         CHECK(!told.balance.has_value());
         CHECK(!told.deposit.has_value());
         CHECK(!told.fuel.has_value());
         CHECK(!told.invite_cost.has_value());
         CHECK(!told.unit.has_value());
         CHECK(!told.covers.has_value());
      }

      // THE INVITE, made by the node as its inviting account: a host's,
      // with no token, no fuel and no gift on its record.
      Key  inviteKey, owner, active;
      auto name   = AccountNumber{"invited01"};
      auto ticket = f.begun("dev").ticket;
      auto made   = f.invited(ticket, inviteKey);
      CHECK(made.id != 0);
      auto record = f.gift(made.id);
      CHECK(record.inviter == inviter);
      CHECK(record.fromHost);
      CHECK(record.token == 0);
      CHECK(record.fuel.value == 0);
      CHECK(record.gift.value == 0);
      CHECK(record.favor == 0);
      CHECK(record.state == GiftState::open);
      CHECK(f.inviterInfo().made_total == 1);

      // WHOEVER HOLDS ITS KEY MAKES THE ACCOUNT, which stands by the
      // inviting account as any invited account does.
      CHECK(!f.taken("invited01"));
      f.accept(inviteKey, name, owner, active);
      auto account = f.record(name);
      CHECK(account.owner.key == owner.pub);
      CHECK(account.active.key == active.pub);
      CHECK(account.partner == inviter);
      CHECK(f.gift(made.id).state == GiftState::used);

      // Another sign-in is given another invite: the account that invites
      // is never out of what an invite takes, since it takes nothing.
      {
         Key  k;
         auto next = f.begun("dev").ticket;
         CHECK(f.invited(next, k).id != made.id);
         CHECK(f.inviterInfo().made_total == 2);
         CHECK(f.t.http(XSignup::service).get<Why>("/status").open);
      }
   }
}

// WHAT BECOMES OF SUCH INVITES is what becomes of any: a used one's row and
// credential are deleted, an unused one is taken back when it has expired.
// Neither held anything, so nothing is paid back.
//
// (The fault: a payment of nothing, in a token there is not, put into the
// transaction that closes them. That transaction fails whole: the used
// invite's row stays and the expired one is never taken back.)
TEST_CASE("x-signup: where nobody bills an unused invite is taken back and a used one deleted, and nothing is paid")
{
   Fixture f{Fixture::Unbilled{}};
   Key     usedKey, unusedKey, owner, active;
   auto    used   = f.invited(f.begun("dev").ticket, usedKey);
   auto    unused = f.invited(f.begun("dev").ticket, unusedKey);
   f.accept(usedKey, AccountNumber{"usedone01"}, owner, active);
   CHECK(f.inviterInfo().unfinished == 2);
   auto exists = [&](std::uint32_t id)
   { return f.t.from(producer).to<Invite>().getInvite(id).returnVal().has_value(); };
   CHECK(exists(used.id));
   CHECK(exists(unused.id));

   // A week and a little later: the next invite that is asked for looks at
   // those two.
   f.t.startBlock((7 * 24 * 60 * 60 + 60) * 1000);
   Key  k;
   auto next = f.invited(f.begun("dev").ticket, k);
   f.settle();
   CHECK(!exists(used.id));
   CHECK(f.gift(used.id).state == GiftState::used);
   CHECK(!exists(unused.id));
   CHECK(f.gift(unused.id).state == GiftState::expired);
   CHECK(exists(next.id));
   CHECK(f.gift(next.id).state == GiftState::open);
   CHECK(f.inviterInfo().unfinished == 1);
}

// A GIFT NEEDS A TOKEN, AND FUEL A SERVICE THAT BILLS. Where nobody bills
// there is neither, and an administrator who sets a gift or a fuel above
// nothing is told so WHEN THE SETTING IS WRITTEN, in words, and not by a
// sign-up that later gives less than the setting says.
//
// (The faults: the setting taken, and a visitor promised a gift the network
// cannot give; "`gift` and `fuel` cannot both be 0" said where both can
// only be 0; the inviting account's acceptance of "the network's token"
// answered as if a token were only not set up yet.)
TEST_CASE("x-signup: where nobody bills a gift or a fuel above nothing is refused when it is set, in words")
{
   Fixture f{Fixture::Unbilled{}};
   auto    put = [&](const std::string& json)
   { return f.t.http(XSignup::service).put<HttpReply>("/config", RawJson{json}); };
   auto gift = [&] { return f.t.http(XSignup::service).get<ConfigView>("/config").gift; };

   for (const std::string bad :
        {R"({"inviter":"signupsvc","open":true,"gift":"100"})",
         R"({"inviter":"signupsvc","open":true,"gift":"0.5"})",
         R"({"inviter":"signupsvc","open":true,"gift":"0","fuel":"7"})",
         R"({"inviter":"signupsvc","open":true,"fuel":"0.0001"})"})
   {
      INFO(bad);
      auto reply = put(bad);
      CHECK(reply.status == HttpStatus::badRequest);
      auto said = errorOf(reply);
      INFO(said);
      CHECK(said.find("Nobody bills on this network") != std::string::npos);
      CHECK(said.find("\"0\"") != std::string::npos);
   }
   // (Nothing of them was kept.)
   CHECK(gift() == "0");
   CHECK(f.status().open);

   // Nothing, said in any of its ways, is the setting here, and the node
   // goes on inviting.
   for (const std::string good :
        {R"({"inviter":"signupsvc","open":true,"dev_provider":true,"gift":"0"})",
         R"({"inviter":"signupsvc","open":true,"dev_provider":true,"gift":"0.0","fuel":"0"})",
         R"({"inviter":"signupsvc","open":true,"dev_provider":true})"})
   {
      INFO(good);
      auto reply = put(good);
      INFO(textOf(reply));
      CHECK(reply.status == HttpStatus::ok);
      CHECK(unitsIn(gift()) == 0);
      CHECK(f.status().open);
   }
   {
      Key k;
      CHECK(f.invited(f.begun("dev").ticket, k).id != 0);
   }

   // THERE IS NO TOKEN FOR THE INVITING ACCOUNT TO ACCEPT, and that is what
   // is said.
   {
      auto reply = f.t.http(XSignup::service).post<HttpReply>("/inviter/accept", RawJson{"{}"});
      CHECK(reply.status == HttpStatus::serviceUnavailable);
      auto said = errorOf(reply);
      INFO(said);
      CHECK(said.find("Nobody bills on this network") != std::string::npos);
      CHECK(said.find("no token") != std::string::npos);
   }
}
