// x-signup: accounts created with an owner and an active key, the encrypted
// account lists, and the node's sponsor acting as recovery partner.
#include <services/local/XSignup.hpp>

#include <algorithm>
#include <catch2/catch_test_macros.hpp>
#include <cctype>
#include <map>
#include <psibase/Actor.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/testerApi.hpp>
#include <services/local/XAdmin.hpp>
#include <services/local/XHttp.hpp>
#include <services/local/XTimer.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthNone.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/PrivateKeyInfo.hpp>
#include <services/system/Spki.hpp>
#include "Guest.hpp"

using namespace psibase;
using namespace LocalService;
using namespace SystemService;
using AuthSig::AccountState;
using AuthSig::KeySpec;
using AuthSig::PrivateKeyInfo;
using AuthSig::SubjectPublicKeyInfo;
using TestGuest::Guest;

namespace
{
   const auto sponsor = AccountNumber{"sponsor1"};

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
   struct CreateRequest
   {
      std::string name;
      KeyInput    owner;
      KeyInput    active;
      PSIO_REFLECT(CreateRequest, name, owner, active)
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
   struct LinkInfo
   {
      std::string                  provider;
      std::string                  handle;
      std::optional<AccountNumber> account;
      std::optional<AccountNumber> pending;
      PSIO_REFLECT(LinkInfo, provider, handle, account, pending)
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
      std::optional<LinkInfo>     link;
      std::optional<RecoveryInfo> recovery;
      PSIO_REFLECT(StartReply, url, link, recovery)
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
      std::optional<LinkInfo>     link;
      std::vector<AccountNumber>  accounts;
      std::optional<RecoveryInfo> recovery;
      PSIO_REFLECT(Status, open, providers, guest, link, accounts, recovery)
   };
   struct SponsorInfo
   {
      AccountNumber account;
      std::string   key;
      bool          ready;
      PSIO_REFLECT(SponsorInfo, account, key, ready)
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
      std::string error;
      PSIO_REFLECT(ErrorBody, error)
   };
   struct TicketReply
   {
      std::string ticket;
      PSIO_REFLECT(TicketReply, ticket)
   };
   struct NameReply
   {
      bool        ok;
      std::string problem;
      bool        taken;
      PSIO_REFLECT(NameReply, ok, problem, taken)
   };
   // One line of a finalise answer, whichever kind it is
   struct FinaliseLine
   {
      std::optional<std::string> status;
      std::optional<bool>        created;
      std::optional<std::string> account;
      std::optional<std::string> error;
      std::optional<std::string> code;
      PSIO_REFLECT(FinaliseLine, status, created, account, error, code)
   };
   struct BeginRequest
   {
      std::string provider;
      std::string app;
      std::string path;
      PSIO_REFLECT(BeginRequest, provider, app, path)
   };
   struct BeginReply
   {
      std::string                ticket;
      std::optional<std::string> url;
      PSIO_REFLECT(BeginReply, ticket, url)
   };
   struct TicketInfo
   {
      std::string                  state;
      std::string                  handle;
      std::string                  provider;
      std::string                  app;
      std::string                  path;
      std::optional<AccountNumber> account;
      PSIO_REFLECT(TicketInfo, state, handle, provider, app, path, account)
   };
   // What finalise says while a request waits
   const std::string waitingText = "Waiting for the network to confirm";
   // The service's own pages
   const std::string ownOrigin = "https://x-signup.psibase.io";
   // The only origin finalise answers: the tester's hosts are under psibase.io
   const std::string vaultOrigin = "https://vault.psibase.io";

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

   // The lines of a finalise answer. Each ends in a newline.
   std::vector<FinaliseLine> linesOf(const HttpReply& reply)
   {
      std::vector<FinaliseLine> result;
      std::string               text(reply.body.begin(), reply.body.end());
      UNSCOPED_INFO(text);
      REQUIRE(reply.status == HttpStatus::ok);
      REQUIRE(reply.contentType == "application/x-ndjson");
      REQUIRE(!text.empty());
      REQUIRE(text.back() == '\n');
      std::size_t start = 0;
      while (start < text.size())
      {
         auto end = text.find('\n', start);
         result.push_back(psio::from_ijson<FinaliseLine>(text.substr(start, end - start)));
         start = end + 1;
      }
      return result;
   }

   // The code of the error a finalise answer ends with, or nothing
   std::string codeOf(const HttpReply& reply)
   {
      return linesOf(reply).back().code.value_or("");
   }

   std::string errorOf(const HttpReply& reply)
   {
      if (reply.contentType != "application/json" || reply.status == HttpStatus::ok)
         return std::string(reply.body.begin(), reply.body.end());
      return psio::from_ijson<ErrorBody>(std::string(reply.body.begin(), reply.body.end())).error;
   }

   // What these tests read of an account
   struct PriorExpiry
   {
      TimePointSec expires;
      PSIO_REFLECT(PriorExpiry, expires)
   };
   struct AccountView
   {
      AuthSig::AuthKey             owner;
      AuthSig::AuthKey             active;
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

   struct Fixture
   {
      DefaultTestChain t;
      int              sent = 0;

      Fixture()
      {
         // The service signs from the head block's time: the chain's time
         // is the tester's own, nowhere near the wall clock.
         nextBlock();
         // A node that creates accounts, with the development provider
         REQUIRE(t.http(XSignup::service)
                     .put<HttpReply>("/config",
                                     RawJson{R"({"open":true,"sponsor":"sponsor1",)"
                                             R"("dev_provider":true,"providers":[]})"})
                     .status == HttpStatus::ok);
         auto info = t.http(XSignup::service).get<SponsorInfo>("/sponsor");
         REQUIRE(info.account == sponsor);
         REQUIRE(!info.ready);
         SubjectPublicKeyInfo key{AuthSig::parseSubjectPublicKeyInfo(info.key)};
         REQUIRE(t.to<AuthSig::AuthSig>()
                     .newAccount(sponsor, KeySpec::of(key), KeySpec::of(key))
                     .succeeded());
         REQUIRE(t.http(XSignup::service).get<SponsorInfo>("/sponsor").ready);
      }

      // Starts a block, a second after the last. The service dates the
      // transactions it issues from the time of the head block, not from
      // the wall clock, and they are valid for eight seconds after it
      // (gofractally/psibase#2512): the block that takes one must be the
      // next few, so a block is started only for a transaction.
      void nextBlock() { t.startBlock(); }

      auto as(const Guest& guest) { return t.http(XSignup::service).auth_bearer(guest.token); }

      Status status(const Guest& guest) { return as(guest).get<Status>("/status"); }

      // Links the guest through the development provider
      void link(const Guest& guest)
      {
         auto reply = as(guest).post<StartReply>("/oauth/start", StartRequest{.provider = "dev"});
         REQUIRE(reply.link.has_value());
         REQUIRE(reply.url.empty());
      }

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

      // A guest becomes the account `name` with these keys
      void create(const Guest& guest, const std::string& name, const Key& owner, const Key& active)
      {
         link(guest);
         auto issued = as(guest).post<IssuedTransaction>(
             "/create", CreateRequest{name, {owner.bytes(), 11}, {active.bytes(), 12}});
         CHECK(issued.valid_seconds > 0);
         push(issued);
      }

      // The account as auth-sig's query service reports it
      AccountView record(AccountNumber account)
      {
         auto query = std::format(
             R"(query {{ account(name: "{}") {{ owner {{ verifier key seq }} active {{ verifier key seq }} partner state priorOwners {{ expires }} }} }})",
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

      // A ticket for the guest's sign-up, issued to this browser
      std::string ticket(const Guest& guest)
      {
         auto reply = as(guest).post<HttpReply>("/ticket", RawJson{"{}"});
         REQUIRE(reply.status == HttpStatus::ok);
         keep(reply);
         return psio::from_ijson<TicketReply>(std::string(reply.body.begin(), reply.body.end()))
             .ticket;
      }

      // A finalise request as the vault's page sends it, or with another
      // Origin, or (empty) with none. It shows the cookie this browser holds
      // for the ticket, or the one given (empty: none).
      HttpRequest finaliseRequest(const std::string&                json,
                                  const std::string&                origin = vaultOrigin,
                                  const std::optional<std::string>& cookie = std::nullopt)
      {
         HttpRequestBuilder builder{XSignup::service};
         if (!origin.empty())
            builder.header("Origin", origin);
         if (auto shown = cookie.value_or(cookieFor(json)); !shown.empty())
            builder.header("Cookie", shown);
         return builder.post("/finalise", RawJson{json});
      }

      std::string finaliseBody(const std::string& ticket)
      {
         return std::format(R"({{"ticket":"{}"}})", ticket);
      }
      std::string finaliseBody(const std::string& ticket,
                               const std::string& name,
                               const Key&         owner,
                               const Key&         active)
      {
         return std::format(
             R"({{"ticket":"{}","name":"{}","owner":{{"key":"{}","seq":11}},"active":{{"key":"{}","seq":12}}}})",
             ticket, name, hex(owner.bytes()), hex(active.bytes()));
      }

      // What x-timer does on a node every half second while finalise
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

      // A finalise request and its answer. One that waits for its account
      // is answered when the service next looks.
      HttpReply finalise(const std::string& json)
      {
         auto pending = t.asyncHttp(finaliseRequest(json));
         if (auto reply = pending.poll())
            return *reply;
         poll();
         return pending.get();
      }

      bool taken(const std::string& name)
      {
         return t.http(XSignup::service).get<NameReply>("/check_name?name=" + name).taken;
      }

      // A request of the service's own pages, or one with another Origin,
      // or (empty) with none
      HttpReply own(const std::string&                path,
                    const std::string&                json,
                    const std::string&                origin = ownOrigin,
                    const std::optional<std::string>& cookie = std::nullopt)
      {
         HttpRequestBuilder builder{XSignup::service};
         if (!origin.empty())
            builder.header("Origin", origin);
         if (auto shown = cookie.value_or(cookieFor(json)); !shown.empty())
            builder.header("Cookie", shown);
         auto reply = t.http(builder.post(path, RawJson{json}));
         keep(reply);
         return reply;
      }
      HttpReply begin(const std::string& provider, const std::string& app, const std::string& path)
      {
         return own("/begin", psio::to_ijson(BeginRequest{provider, app, path}));
      }
      BeginReply begun(const std::string& provider, const std::string& app, const std::string& path)
      {
         auto reply = begin(provider, app, path);
         INFO(std::string(reply.body.begin(), reply.body.end()));
         REQUIRE(reply.status == HttpStatus::ok);
         return psio::from_ijson<BeginReply>(std::string(reply.body.begin(), reply.body.end()));
      }
      HttpReply info(const std::string& ticket) { return own("/ticket/info", finaliseBody(ticket)); }
      TicketInfo infoOf(const std::string& ticket)
      {
         auto reply = info(ticket);
         INFO(std::string(reply.body.begin(), reply.body.end()));
         REQUIRE(reply.status == HttpStatus::ok);
         return psio::from_ijson<TicketInfo>(std::string(reply.body.begin(), reply.body.end()));
      }
      // The node's configuration, with a provider that has pages of its own
      void configure(bool open)
      {
         REQUIRE(t.http(XSignup::service)
                     .put<HttpReply>(
                         "/config",
                         RawJson{std::format(
                             R"({{"open":{},"sponsor":"sponsor1","dev_provider":true,)"
                             R"("providers":[{{"name":"x","client_id":"cid","client_secret":"sec"}}]}})",
                             open ? "true" : "false")})
                     .status == HttpStatus::ok);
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

TEST_CASE("x-signup: an account is created with an owner key and an active key")
{
   Fixture f;
   auto    guest = TestGuest::login(f.t);
   Key     owner, active;
   auto    name = AccountNumber{"newcomer1"};

   // Not before a provider sign-in
   {
      auto reply = f.as(guest).post<HttpReply>(
          "/create", CreateRequest{"newcomer1", {owner.bytes(), 1}, {active.bytes(), 2}});
      CHECK(reply.status == HttpStatus::forbidden);
   }
   f.link(guest);
   CHECK(f.status(guest).accounts.empty());

   // The guest uses the node a little before becoming an account.
   for (int i = 0; i < 2; ++i)
      REQUIRE(f.t.http(AuthSig::AuthSig::service)
                  .auth_bearer(guest.token)
                  .post<HttpReply>("/graphql",
                                   GraphQLBody{R"(query { account(name: "nobody") { account } })"})
                  .status == HttpStatus::ok);

   // A key no verifier accepts is refused before anything is signed.
   {
      auto bad = owner.bytes();
      bad.push_back(0);
      auto reply = f.as(guest).post<HttpReply>(
          "/create", CreateRequest{"newcomer1", {bad, 1}, {active.bytes(), 2}});
      CHECK(reply.status == HttpStatus::badRequest);
      reply = f.as(guest).post<HttpReply>(
          "/create", CreateRequest{"newcomer1", {owner.bytes(), 1}, {{}, 2}});
      CHECK(reply.status == HttpStatus::badRequest);
   }

   // The sequence values may be written as numbers or as decimal strings.
   auto body = std::format(
       R"({{"name":"newcomer1","owner":{{"key":"{}","seq":"18446744073709551615"}},"active":{{"key":"{}","seq":7}}}})",
       hex(owner.bytes()), hex(active.bytes()));
   auto issued = f.as(guest).post<IssuedTransaction>("/create", RawJson{body});
   // Held for this guest until it lands
   CHECK(f.status(guest).link->pending == name);
   f.push(issued);

   auto record = f.record(name);
   CHECK(record.owner.key == owner.pub);
   CHECK(record.owner.seq == 18446744073709551615ull);
   CHECK(record.active.key == active.pub);
   CHECK(record.active.seq == 7);
   // The sponsor created it, and so is its recovery partner.
   CHECK(record.partner == sponsor);
   // Neither key is the guest's.
   CHECK(record.owner.key != guest.pub);
   CHECK(record.active.key != guest.pub);

   auto status = f.status(guest);
   REQUIRE(status.link);
   CHECK(status.link->account == name);
   CHECK(!status.link->pending);
   CHECK(status.accounts == std::vector{name});
   CHECK(!status.recovery);

   // One account per provider identity
   {
      Key  o, a;
      auto reply = f.as(guest).post<HttpReply>(
          "/create", CreateRequest{"another01", {o.bytes(), 1}, {a.bytes(), 2}});
      CHECK(reply.status == HttpStatus::conflict);
   }

   // The account is still this guest's while it is paused or frozen.
   transactor<AuthSig::AuthSig> as{name, AuthSig::AuthSig::service};
   f.act(as.pause(), owner);
   CHECK(f.record(name).state == AccountState::paused);
   CHECK(f.status(guest).accounts == std::vector{name});
   f.act(as.freeze(), owner);
   CHECK(f.status(guest).accounts == std::vector{name});
}

TEST_CASE("x-signup: a creation that is taken by another owner key is not this guest's")
{
   Fixture f;
   auto    guest = TestGuest::login(f.t);
   Key     owner, active, thief;
   auto    name = AccountNumber{"contested1"};
   f.link(guest);
   auto issued = f.as(guest).post<IssuedTransaction>(
       "/create", CreateRequest{"contested1", {owner.bytes(), 1}, {active.bytes(), 2}});
   // Somebody else creates the name first, with another owner key.
   REQUIRE(f.t.to<AuthSig::AuthSig>()
               .newAccount(name, KeySpec::of(thief.pub), KeySpec::of(thief.pub))
               .succeeded());
   auto status = f.status(guest);
   CHECK(status.accounts.empty());
   CHECK(!status.link->account);
   CHECK(!status.link->pending);
}

TEST_CASE("x-signup: signing up cannot produce the guest account")
{
   // `guest` is an account like any other (gofractally/psibase #2307), so
   // the name is taken; and it is shorter than the names sign-up gives out.
   Fixture f;
   auto    visitor = TestGuest::login(f.t);
   Key     owner, active;
   AccountNumber name{"guest"};
   f.link(visitor);
   auto reply = f.as(visitor).post<HttpReply>(
       "/create", CreateRequest{name.str(), {owner.bytes(), 1}, {active.bytes(), 2}});
   CHECK(reply.status == HttpStatus::badRequest);
   CHECK(errorOf(reply).find("Names need at least") != std::string::npos);

   auto status = f.status(visitor);
   CHECK(status.accounts.empty());
   CHECK(!status.link->account);
   CHECK(!status.link->pending);

   // The account is as boot made it: it uses auth-none, so it has no
   // keys, the visitor's or anybody's.
   CHECK(f.t.to<Accounts>().getAuthOf(name).returnVal() ==
         AuthNone::service);

   // The visitor can still sign up under another name.
   f.create(visitor, "newcomer2", owner, active);
   CHECK(f.status(visitor).accounts == std::vector{AccountNumber{"newcomer2"}});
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

TEST_CASE("x-signup: the sponsor acts as recovery partner for a user who signs in again")
{
   Fixture f;
   auto    guest = TestGuest::login(f.t);
   Key     owner, active;
   auto    name = AccountNumber{"recoverme"};
   f.create(guest, "recoverme", owner, active);
   transactor<AuthSig::AuthSig> as{name, AuthSig::AuthSig::service};

   // The user comes back with another passkey: another guest.
   auto again = TestGuest::login(f.t);
   REQUIRE(again.id != guest.id);

   auto partner = [&](const Guest& g, const std::string& what, PartnerRequest request)
   { return f.as(g).post<HttpReply>("/partner/" + what, request); };

   f.act(as.pause(), owner);
   REQUIRE(f.record(name).state == AccountState::paused);

   // Nothing without a grant
   CHECK(partner(again, "end-pause", {name}).status == HttpStatus::forbidden);
   CHECK(partner(guest, "end-pause", {name}).status == HttpStatus::forbidden);
   // nor without a session
   CHECK(f.t.http(XSignup::service)
             .post<HttpReply>("/partner/end-pause", PartnerRequest{name})
             .status == HttpStatus::unauthorized);
   CHECK(!f.status(again).recovery);

   // A sign-in for an account that was not created with it earns nothing.
   Key stranger;
   auto notOurs = AccountNumber{"notsignup"};
   REQUIRE(f.t.to<AuthSig::AuthSig>()
               .newAccount(notOurs, KeySpec::of(stranger.pub), KeySpec::of(stranger.pub))
               .succeeded());
   CHECK(f.recover(again, notOurs).status == HttpStatus::forbidden);
   CHECK(f.recover(again, AccountNumber{"nosuchacct"}).status == HttpStatus::forbidden);
   CHECK(!f.status(again).recovery);
   // A recovery needs to say for which account.
   CHECK(f.as(again)
             .post<HttpReply>("/oauth/start",
                              StartRequest{.provider = "dev", .purpose = "recover"})
             .status == HttpStatus::badRequest);

   // Signing in again with the identity the account was created with does.
   {
      auto reply = f.recover(again, name);
      REQUIRE(reply.status == HttpStatus::ok);
      auto granted = psio::from_ijson<StartReply>(std::string(reply.body.begin(), reply.body.end()));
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

   // The sponsor ends the pause.
   {
      auto reply = partner(again, "end-pause", {name});
      REQUIRE(reply.status == HttpStatus::ok);
      f.push(psio::from_ijson<IssuedTransaction>(std::string(reply.body.begin(), reply.body.end())));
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
      f.push(psio::from_ijson<IssuedTransaction>(std::string(reply.body.begin(), reply.body.end())));
   }

   auto issue = [&](const std::string& what, PartnerRequest request)
   {
      REQUIRE(f.recover(again, name).status == HttpStatus::ok);
      auto reply = partner(again, what, std::move(request));
      INFO(errorOf(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      f.push(psio::from_ijson<IssuedTransaction>(std::string(reply.body.begin(), reply.body.end())));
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
   // The account is still this identity's, with its new owner key.
   CHECK(f.status(guest).accounts == std::vector{name});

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

   // Once the sponsor is no longer the account's partner, it does nothing for it.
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

TEST_CASE("x-signup: the node creates the account of a ticket")
{
   Fixture f;
   auto    guest = TestGuest::login(f.t);
   Key     owner, active;
   auto    name = AccountNumber{"finalise1"};

   // A ticket takes a guest session, as /create does.
   CHECK(f.t.http(XSignup::service).post<HttpReply>("/ticket", RawJson{"{}"}).status ==
         HttpStatus::unauthorized);

   f.link(guest);
   auto ticket = f.ticket(guest);
   CHECK(ticket.size() == 43);
   CHECK(f.ticket(guest) != ticket);

   // Asked before anything was: there is nothing to report.
   CHECK(codeOf(f.finalise(f.finaliseBody(ticket))) == "not-confirmed");

   auto body  = f.finaliseBody(ticket, "finalise1", owner, active);
   auto reply = f.finalise(body);
   auto lines = linesOf(reply);
   REQUIRE(lines.size() == 2);
   CHECK(lines[0].status == waitingText);
   CHECK(lines[1].created == true);
   CHECK(lines[1].account == "finalise1");
   CHECK(headerOf(reply, "access-control-allow-origin") == vaultOrigin);
   CHECK(headerOf(reply, "cache-control") == "no-store");
   // The vault's page asks with the ticket's cookie.
   CHECK(headerOf(reply, "access-control-allow-credentials") == "true");

   // The account exists, with the keys that were given. Nobody pushed
   // anything: the node took the transaction from the service.
   auto record = f.record(name);
   CHECK(record.owner.key == owner.pub);
   CHECK(record.owner.seq == 11);
   CHECK(record.active.key == active.pub);
   CHECK(record.active.seq == 12);
   CHECK(record.partner == sponsor);
   auto status = f.status(guest);
   CHECK(status.accounts == std::vector{name});
   REQUIRE(status.link);
   CHECK(status.link->account == name);
   CHECK(!status.link->pending);

   // Asking again, with the same body or with the ticket alone, is
   // answered at once with the same result.
   for (const auto& again : {body, f.finaliseBody(ticket)})
   {
      auto pending = f.t.asyncHttp(f.finaliseRequest(again));
      auto answer  = pending.poll();
      REQUIRE(answer.has_value());
      auto told = linesOf(*answer);
      REQUIRE(told.size() == 1);
      CHECK(told[0].created == true);
      CHECK(told[0].account == "finalise1");
   }

   // Another name and other keys with the same ticket: the first one's
   // result, and no second account.
   {
      Key  o, a;
      auto told = linesOf(f.finalise(f.finaliseBody(ticket, "finalise2", o, a)));
      CHECK(told.back().created == true);
      CHECK(told.back().account == "finalise1");
      CHECK(!f.taken("finalise2"));
      CHECK(f.record(name).owner.key == owner.pub);
   }

   // Another ticket of the same sign-in does not make a second account either.
   {
      Key  o, a;
      auto other = f.ticket(guest);
      auto told  = f.finalise(f.finaliseBody(other, "finalise3", o, a));
      CHECK(codeOf(told) == "not-verified");
      CHECK(!f.taken("finalise3"));
   }
   // Nor does /create, which sees the account the ticket made.
   {
      Key  o, a;
      auto told = f.as(guest).post<HttpReply>(
          "/create", CreateRequest{"finalise4", {o.bytes(), 1}, {a.bytes(), 2}});
      CHECK(told.status == HttpStatus::conflict);
   }
}

TEST_CASE("x-signup: finalise answers the vault's pages only")
{
   Fixture f;
   auto    guest = TestGuest::login(f.t);
   Key     owner, active;
   f.link(guest);
   auto ticket = f.ticket(guest);
   auto body   = f.finaliseBody(ticket, "vaultonly1", owner, active);

   // Any other origin, or none: refused, with nothing a browser would let
   // a page read.
   for (const std::string origin :
        {"", "https://supervisor.psibase.io", "https://psibase.io", "https://evil.psibase.io",
         "http://vault.psibase.io", "https://vault.psibase.io:8080",
         "https://vault.psibase.io.evil.example", "https://x-signup.psibase.io", "null"})
   {
      INFO(origin);
      auto reply = f.t.http(f.finaliseRequest(body, origin));
      CHECK(reply.status == HttpStatus::forbidden);
      CHECK(headerOf(reply, "access-control-allow-origin").empty());
      CHECK(headerOf(reply, "access-control-allow-credentials").empty());

      HttpRequestBuilder builder{XSignup::service};
      if (!origin.empty())
         builder.header("Origin", origin);
      auto preflight = f.t.http(builder.header("Access-Control-Request-Method", "POST")
                                    .header("Access-Control-Request-Headers", "content-type")
                                    .request("OPTIONS", "/finalise"));
      CHECK(preflight.status == HttpStatus::forbidden);
      CHECK(headerOf(preflight, "access-control-allow-origin").empty());
      CHECK(headerOf(preflight, "access-control-allow-credentials").empty());
   }
   CHECK(!f.taken("vaultonly1"));
   CHECK(!f.status(guest).link->pending);

   // The preflight of the vault's page
   {
      HttpRequestBuilder builder{XSignup::service};
      auto               preflight =
          f.t.http(builder.header("Origin", vaultOrigin)
                       .header("Access-Control-Request-Method", "POST")
                       .header("Access-Control-Request-Headers", "content-type")
                       .request("OPTIONS", "/finalise"));
      CHECK(preflight.status == HttpStatus::ok);
      CHECK(headerOf(preflight, "access-control-allow-origin") == vaultOrigin);
      CHECK(headerOf(preflight, "access-control-allow-methods") == "POST");
      CHECK(headerOf(preflight, "access-control-allow-headers") == "content-type");
      // With credentials: the origin by name, never `*`.
      CHECK(headerOf(preflight, "access-control-allow-credentials") == "true");
   }

   // A body that is not a finalise request is the one thing answered 400.
   for (const std::string bad :
        {std::string{"nonsense"}, std::string{"{}"},
         std::format(R"({{"ticket":"{}","name":"vaultonly1"}})", ticket),
         std::format(R"({{"ticket":"{}","name":"vaultonly1","owner":{{"key":"00","seq":1}},"active":{{"key":"00","seq":1}}}})",
                     ticket)})
   {
      INFO(bad);
      auto reply = f.t.http(f.finaliseRequest(bad));
      CHECK(reply.status == HttpStatus::badRequest);
      CHECK(headerOf(reply, "access-control-allow-origin") == vaultOrigin);
   }
   CHECK(!f.taken("vaultonly1"));

   // The old routes still answer the supervisor's pages, and not the vault's.
   auto old = f.t.http(XSignup::service).header("Origin", vaultOrigin).get<HttpReply>("/status");
   CHECK(headerOf(old, "access-control-allow-origin").empty());
   old = f.t.http(XSignup::service)
             .header("Origin", "https://supervisor.psibase.io")
             .get<HttpReply>("/status");
   CHECK(headerOf(old, "access-control-allow-origin") == "https://supervisor.psibase.io");
}

TEST_CASE("x-signup: what finalise refuses, and that the ticket lives on")
{
   Fixture f;
   Key     owner, active;

   // No such ticket
   CHECK(codeOf(f.finalise(f.finaliseBody(std::string(43, 'A'), "refused01", owner, active))) ==
         "ticket-unknown");
   CHECK(codeOf(f.finalise(f.finaliseBody("abc", "refused01", owner, active))) ==
         "ticket-unknown");
   CHECK(codeOf(f.finalise(f.finaliseBody(std::string(43, 'A')))) == "ticket-unknown");

   // A ticket made before the provider step is complete
   auto early  = TestGuest::login(f.t);
   auto ticket = f.ticket(early);
   CHECK(codeOf(f.finalise(f.finaliseBody(ticket, "refused01", owner, active))) == "not-verified");
   CHECK(codeOf(f.finalise(f.finaliseBody(ticket))) == "not-verified");
   CHECK(!f.taken("refused01"));
   // ... is good once it is.
   f.link(early);

   // A name that is taken, and names that cannot be accounts
   {
      auto reply = f.finalise(f.finaliseBody(ticket, sponsor.str(), owner, active));
      auto lines = linesOf(reply);
      REQUIRE(lines.size() == 1);
      CHECK(lines[0].code == "name-taken");
      CHECK(lines[0].error.value_or("").find("taken") != std::string::npos);
      CHECK(headerOf(reply, "access-control-allow-origin") == vaultOrigin);
      // Asked where the sign-up stands: that error.
      CHECK(codeOf(f.finalise(f.finaliseBody(ticket))) == "name-taken");
   }
   for (const std::string bad : {"short", "x-refused1", "refused01-", "Refused01"})
   {
      INFO(bad);
      CHECK(codeOf(f.finalise(f.finaliseBody(ticket, bad, owner, active))) == "name-invalid");
   }
   CHECK(!f.status(early).link->pending);

   // A node that has stopped creating accounts
   auto config = [&](bool open)
   {
      REQUIRE(f.t.http(XSignup::service)
                  .put<HttpReply>("/config",
                                  RawJson{std::format(R"({{"open":{},"sponsor":"sponsor1",)"
                                                      R"("dev_provider":true,"providers":[]}})",
                                                      open ? "true" : "false")})
                  .status == HttpStatus::ok);
   };
   config(false);
   CHECK(codeOf(f.finalise(f.finaliseBody(ticket, "refused01", owner, active))) == "closed");
   CHECK(!f.taken("refused01"));
   config(true);

   // After all of that the ticket still makes its account.
   auto lines = linesOf(f.finalise(f.finaliseBody(ticket, "refused01", owner, active)));
   CHECK(lines.back().created == true);
   CHECK(lines.back().account == "refused01");
   CHECK(f.record(AccountNumber{"refused01"}).owner.key == owner.pub);
   CHECK(f.status(early).accounts == std::vector{AccountNumber{"refused01"}});
}

TEST_CASE("x-signup: finalise requests for one ticket wait together, up to a bound")
{
   Fixture f;
   auto    guest = TestGuest::login(f.t);
   Key     owner, active, owner2, active2;
   f.link(guest);
   auto ticket = f.ticket(guest);

   // Nothing the service hands to the node is run until the test says so.
   f.t.setAutoRun(false);
   std::vector<AsyncHttpReply> waiting;
   // The first request signs and hands in a transaction, and waits.
   waiting.push_back(
       f.t.asyncHttp(f.finaliseRequest(f.finaliseBody(ticket, "together1", owner, active))));
   // A second, for another name with other keys, waits for the first one's.
   waiting.push_back(
       f.t.asyncHttp(f.finaliseRequest(f.finaliseBody(ticket, "together2", owner2, active2))));
   // As many wait as may: 64.
   while (waiting.size() < 64)
      waiting.push_back(f.t.asyncHttp(f.finaliseRequest(f.finaliseBody(ticket))));
   // One more is told at once to ask again.
   {
      auto over   = f.t.asyncHttp(f.finaliseRequest(f.finaliseBody(ticket)));
      auto answer = over.poll();
      REQUIRE(answer.has_value());
      CHECK(codeOf(*answer) == "not-confirmed");
   }
   // The account does not exist yet: a look answers nobody.
   f.poll();
   CHECK(!waiting.front().poll().has_value());
   CHECK(!waiting.back().poll().has_value());
   CHECK(f.status(guest).link->pending == AccountNumber{"together1"});

   // The node runs what it was handed.
   f.t.runAll();
   f.t.setAutoRun(true);
   f.poll();
   for (std::size_t i = 0; i < waiting.size(); ++i)
   {
      INFO(i);
      auto answer = waiting[i].poll();
      REQUIRE(answer.has_value());
      auto lines = linesOf(*answer);
      REQUIRE(lines.size() == 2);
      CHECK(lines[0].status == waitingText);
      CHECK(lines[1].created == true);
      CHECK(lines[1].account == "together1");
   }
   // One account, with the first request's keys.
   CHECK(f.record(AccountNumber{"together1"}).owner.key == owner.pub);
   CHECK(!f.taken("together2"));
   CHECK(f.status(guest).accounts == std::vector{AccountNumber{"together1"}});

   // Nothing waits any more: a new request is answered at once.
   auto after  = f.t.asyncHttp(f.finaliseRequest(f.finaliseBody(ticket)));
   auto answer = after.poll();
   REQUIRE(answer.has_value());
   CHECK(linesOf(*answer).back().created == true);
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
                                           {"/name", "/name.js"},
                                           {"/?app=homepage&path=%2F", "/how.js"},
                                           {"/name?ticket=abc", "/name.js"}})
   {
      INFO(path);
      auto reply = get(path);
      CHECK(reply.status == HttpStatus::ok);
      CHECK(reply.contentType == "text/html");
      CHECK(headerOf(reply, "content-security-policy") == policy);
      CHECK(headerOf(reply, "referrer-policy") == "no-referrer");
      CHECK(headerOf(reply, "cache-control") == "no-cache");
      std::string text(reply.body.begin(), reply.body.end());
      CHECK(text.starts_with("<!doctype html>"));
      CHECK(text.find("src=\"" + script + "\"") != std::string::npos);
      CHECK(text.find("href=\"/signup.css\"") != std::string::npos);
   }
   for (const auto& [path, type] : Pairs{{"/how.js", "text/javascript"},
                                         {"/name.js", "text/javascript"},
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
      auto        reply = get("/how.js");
      std::string text(reply.body.begin(), reply.body.end());
      CHECK(text.find("\"/begin\"") != std::string::npos);
      reply = get("/name.js");
      text.assign(reply.body.begin(), reply.body.end());
      CHECK(text.find("\"/ticket/info\"") != std::string::npos);
   }
   CHECK(get("/other.js").status == HttpStatus::notFound);
   CHECK(get("/name.html").status == HttpStatus::notFound);
}

TEST_CASE("x-signup: a sign-up begun on the service's own page")
{
   Fixture f;
   Key     owner, active;

   // The first request: no session; the development provider has no page
   // and answers at once. The ticket is issued to this browser.
   auto reply = f.begin("dev", "homepage", "/welcome?from=menu");
   REQUIRE(reply.status == HttpStatus::ok);
   CHECK(headerOf(reply, "set-cookie").starts_with("__Host-SIGNUP-T-"));
   CHECK(headerOf(reply, "cache-control") == "no-store");
   CHECK(headerOf(reply, "access-control-allow-origin").empty());
   auto begun = psio::from_ijson<BeginReply>(std::string(reply.body.begin(), reply.body.end()));
   CHECK(begun.ticket.size() == 43);
   CHECK(!begun.url);

   auto info = f.infoOf(begun.ticket);
   CHECK(info.state == "verified");
   CHECK(info.handle == "developer");
   CHECK(info.provider == "Development sign-in (no identity check)");
   CHECK(info.app == "homepage");
   CHECK(info.path == "/welcome?from=menu");
   CHECK(!info.account);

   // The vault's page finalises it.
   auto lines =
       linesOf(f.finalise(f.finaliseBody(begun.ticket, "begun0001", owner, active)));
   CHECK(lines.front().status == waitingText);
   CHECK(lines.back().created == true);
   CHECK(lines.back().account == "begun0001");
   CHECK(f.record(AccountNumber{"begun0001"}).owner.key == owner.pub);
   info = f.infoOf(begun.ticket);
   CHECK(info.state == "created");
   CHECK(info.account == AccountNumber{"begun0001"});
   CHECK(info.app == "homepage");

   // Each sign-up through the development provider is an identity of its
   // own: another makes another account.
   {
      Key  o, a;
      auto next = f.begun("dev", "homepage", "/");
      CHECK(next.ticket != begun.ticket);
      CHECK(linesOf(f.finalise(f.finaliseBody(next.ticket, "begun0002", o, a))).back().created ==
            true);
   }

   // Only the service's own pages ask.
   for (const std::string origin :
        {"", "https://vault.psibase.io", "https://supervisor.psibase.io", "https://psibase.io",
         "http://x-signup.psibase.io", "https://x-signup.psibase.io:8080",
         "https://x-signup.psibase.io.evil.example"})
   {
      INFO(origin);
      CHECK(f.own("/begin", R"({"provider":"dev","app":"homepage","path":"/"})", origin).status ==
            HttpStatus::forbidden);
      CHECK(f.own("/ticket/info", f.finaliseBody(begun.ticket), origin).status ==
            HttpStatus::forbidden);
   }

   // What is not an app, a page of one, or a way this node offers
   for (const std::string app : {"", "Homepage", "home_page", "9lives", "home.page",
                                 "abcdefghijklmnopqrs", "home page"})
   {
      INFO(app);
      CHECK(f.begin("dev", app, "/").status == HttpStatus::badRequest);
   }
   for (const std::string path :
        {std::string{}, std::string{"welcome"}, std::string{"//evil.example/"},
         std::string{"/a\\b"}, std::string{"/a\nb"}, std::string{"https://evil.example/"},
         "/" + std::string(2048, 'a')})
   {
      INFO(path);
      CHECK(f.begin("dev", "homepage", path).status == HttpStatus::badRequest);
   }
   CHECK(f.begin("nobody", "homepage", "/").status == HttpStatus::notFound);
   CHECK(f.own("/begin", "nonsense").status == HttpStatus::badRequest);
   CHECK(f.own("/begin", R"({"provider":"dev"})").status == HttpStatus::badRequest);

   // A ticket that is not known
   CHECK(f.info(std::string(43, 'A')).status == HttpStatus::notFound);
   CHECK(f.info("abc").status == HttpStatus::notFound);
   CHECK(f.own("/ticket/info", "{}").status == HttpStatus::badRequest);

   // A ticket of the sign-in page's flow names no app.
   {
      auto guest = TestGuest::login(f.t);
      auto told  = f.infoOf(f.ticket(guest));
      CHECK(told.state == "started");
      CHECK(told.app.empty());
      CHECK(told.handle.empty());
      CHECK(told.provider.empty());
   }

   // A node that has stopped creating accounts begins none.
   f.configure(false);
   reply = f.begin("dev", "homepage", "/");
   CHECK(reply.status == HttpStatus::forbidden);
   CHECK(errorOf(reply).find("not creating accounts") != std::string::npos);
   // What was begun can still be asked about.
   CHECK(f.infoOf(begun.ticket).state == "created");
}

TEST_CASE("x-signup: the ticket rides the provider's round trip")
{
   Fixture f;
   f.configure(true);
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
   auto begin = [&](const std::string& path)
   {
      auto reply = f.begin("x", "homepage", path);
      REQUIRE(reply.status == HttpStatus::ok);
      Begun result{
          psio::from_ijson<BeginReply>(std::string(reply.body.begin(), reply.body.end()))};
      auto set  = headerOf(reply, "set-cookie");
      auto end  = set.find(';');
      REQUIRE(end != std::string::npos);
      result.cookie     = set.substr(0, end);
      result.attributes = set.substr(end);
      return result;
   };
   const std::string back = "/?app=homepage&path=%2Fwelcome%3Ffrom%3Dmenu&provider_error=";

   auto mine  = begin("/welcome?from=menu");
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
   CHECK(cookiesOf(f.begin("dev", "homepage", "/")).size() == 1);
   CHECK(headerOf(f.begin("dev", "homepage", "/"), "set-cookie").starts_with("__Host-SIGNUP-T-"));
   // A round trip's answer sets both: its own first, then the ticket's.
   {
      auto set = cookiesOf(f.begin("x", "homepage", "/"));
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
   CHECK(info.app == "homepage");

   // A ticket whose provider step is not complete makes no account.
   {
      Key o, a;
      CHECK(codeOf(f.finalise(f.finaliseBody(begun.ticket, "ridden001", o, a))) == "not-verified");
   }

   // A second sign-up, begun in another tab or another browser, has a
   // cookie of its own beside the first.
   auto other = begin("/welcome?from=menu");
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
   // visitor said no at the provider: back to the first page, which is
   // given the app and the page again, and the cookie is cleared.
   auto reply = callback("error=access_denied&state=" + state, mine.cookie + "; " + other.cookie);
   CHECK(reply.status == HttpStatus::seeOther);
   CHECK(headerOf(reply, "location") == back + "cancelled");
   CHECK(headerOf(reply, "referrer-policy") == "no-referrer");
   CHECK(headerOf(reply, "set-cookie") ==
         nameOf(mine.cookie) + "=; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=0");
   // The round trip is over: its state is good once, and coming here
   // again goes to the first page, with the app to go back to.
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

   // A state nobody was given: the first page, with no app to name.
   reply = callback("code=abc&state=" + std::string(64, 'a'));
   CHECK(reply.status == HttpStatus::seeOther);
   CHECK(headerOf(reply, "location") == "/?provider_error=unknown");
   reply = callback("code=abc", mine.cookie);
   CHECK(headerOf(reply, "location") == "/?provider_error=unknown");

   // The sign-in page's own round trip is as it was: its state comes back
   // to the sign-in page.
   {
      auto guest = TestGuest::login(f.t);
      auto start = f.as(guest).post<StartReply>(
          "/oauth/start", StartRequest{.provider = "x", .browser = std::string(64, 'b')});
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
   Fixture f;
   Key     owner, active;
   auto    nameOf  = [](const std::string& cookie) { return cookie.substr(0, cookie.find('=')); };
   auto    valueOf = [](const std::string& cookie) { return cookie.substr(cookie.find('=') + 1); };
   auto    page    = [&](const std::string& ticket, const std::string& cookie)
   {
      auto client = f.t.http(XSignup::service);
      if (!cookie.empty())
         client.header("Cookie", cookie);
      return client.get<HttpReply>("/name?ticket=" + ticket);
   };
   const std::string attributes = "; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=3600";

   // The ticket comes with a secret of its own, for this host only, that
   // no script reads, for as long as the ticket lives. Its name comes from
   // the ticket; the secret is in the cookie and nowhere else.
   auto reply = f.begin("dev", "homepage", "/welcome");
   REQUIRE(reply.status == HttpStatus::ok);
   auto mine = psio::from_ijson<BeginReply>(std::string(reply.body.begin(), reply.body.end()));
   auto set  = cookiesOf(reply);
   REQUIRE(set.size() == 1);
   auto mineCookie = set[0].substr(0, set[0].find(';'));
   CHECK(nameOf(mineCookie) == Fixture::ticketCookieName(mine.ticket));
   CHECK(nameOf(mineCookie).size() == std::string("__Host-SIGNUP-T-").size() + 8);
   CHECK(valueOf(mineCookie).size() == 43);
   CHECK(set[0].substr(mineCookie.size()) == attributes);
   CHECK(std::string(reply.body.begin(), reply.body.end()).find(valueOf(mineCookie)) ==
         std::string::npos);
   CHECK(f.cookieOf(mine.ticket) == mineCookie);

   // Somebody else's sign-up, verified as them, whose ticket this browser
   // is handed in a link: this browser holds its own cookie, not that one.
   reply       = f.begin("dev", "homepage", "/welcome");
   auto theirs = psio::from_ijson<BeginReply>(std::string(reply.body.begin(), reply.body.end()));
   auto theirCookie = f.cookieOf(theirs.ticket);
   REQUIRE(!theirCookie.empty());
   CHECK(nameOf(theirCookie) != nameOf(mineCookie));
   CHECK(valueOf(theirCookie) != valueOf(mineCookie));

   const std::string back = "/?app=homepage&path=%2Fwelcome&provider_error=other-browser";
   for (const std::string cookie :
        {std::string{}, mineCookie, nameOf(theirCookie) + "=" + valueOf(mineCookie),
         nameOf(theirCookie) + "=", nameOf(theirCookie) + "=" + std::string(43, 'A'),
         nameOf(mineCookie) + "=" + valueOf(theirCookie)})
   {
      INFO(cookie);
      // The name page: the first page instead, which says so.
      auto shown = page(theirs.ticket, cookie);
      CHECK(shown.status == HttpStatus::seeOther);
      CHECK(headerOf(shown, "location") == back);
      CHECK(cookiesOf(shown).empty());
      CHECK(shown.body.empty());
      // What the name page asks: nothing of the ticket.
      auto told = f.own("/ticket/info", f.finaliseBody(theirs.ticket), ownOrigin, cookie);
      CHECK(told.status == HttpStatus::forbidden);
      auto said = psio::from_ijson<FinaliseLine>(std::string(told.body.begin(), told.body.end()));
      CHECK(said.code == "other-browser");
      CHECK(said.error.value_or("").find("another browser") != std::string::npos);
      CHECK(std::string(told.body.begin(), told.body.end()).find("developer") == std::string::npos);
      CHECK(cookiesOf(told).empty());
      // The vault's page: no account, and the ticket is not touched.
      for (const auto& body : {f.finaliseBody(theirs.ticket),
                               f.finaliseBody(theirs.ticket, "handed001", owner, active)})
      {
         auto pending = f.t.asyncHttp(f.finaliseRequest(body, vaultOrigin, cookie));
         auto answer  = pending.poll();
         REQUIRE(answer.has_value());
         auto lines = linesOf(*answer);
         REQUIRE(lines.size() == 1);
         CHECK(lines[0].code == "other-browser");
         CHECK(headerOf(*answer, "access-control-allow-origin") == vaultOrigin);
         CHECK(headerOf(*answer, "access-control-allow-credentials") == "true");
         CHECK(cookiesOf(*answer).empty());
      }
      CHECK(!f.taken("handed001"));
   }

   // In the browser it was issued to, each step is taken, and sets the
   // cookie again, unchanged, for the time the ticket has left.
   auto shown = page(theirs.ticket, theirCookie);
   CHECK(shown.status == HttpStatus::ok);
   CHECK(shown.contentType == "text/html");
   CHECK(cookiesOf(shown) == std::vector{theirCookie + attributes});
   CHECK(std::string(shown.body.begin(), shown.body.end()).find(valueOf(theirCookie)) ==
         std::string::npos);
   // (Among the cookies of other sign-ups, as a browser sends them.)
   CHECK(page(theirs.ticket, mineCookie + "; " + theirCookie).status == HttpStatus::ok);
   auto told = f.info(theirs.ticket);
   CHECK(told.status == HttpStatus::ok);
   CHECK(cookiesOf(told) == std::vector{theirCookie + attributes});
   CHECK(std::string(told.body.begin(), told.body.end()).find(valueOf(theirCookie)) ==
         std::string::npos);
   CHECK(f.infoOf(theirs.ticket).state == "verified");
   {
      auto pending = f.t.asyncHttp(f.finaliseRequest(f.finaliseBody(theirs.ticket)));
      auto answer  = pending.poll();
      REQUIRE(answer.has_value());
      CHECK(codeOf(*answer) == "not-confirmed");
      CHECK(cookiesOf(*answer) == std::vector{theirCookie + attributes});
   }
   auto lines = linesOf(f.finalise(f.finaliseBody(theirs.ticket, "handed002", owner, active)));
   CHECK(lines.back().created == true);
   CHECK(lines.back().account == "handed002");
   // The cookie is kept when the account exists: asking again is answered.
   CHECK(f.infoOf(theirs.ticket).state == "created");
   CHECK(linesOf(f.finalise(f.finaliseBody(theirs.ticket))).back().created == true);
   CHECK(page(theirs.ticket, theirCookie).status == HttpStatus::ok);
   CHECK(page(theirs.ticket, "").status == HttpStatus::seeOther);

   // A ticket nobody was given, or no ticket: the page, which says so.
   CHECK(page(std::string(43, 'A'), "").status == HttpStatus::ok);
   CHECK(page("abc", "").status == HttpStatus::ok);
   CHECK(cookiesOf(page(std::string(43, 'A'), mineCookie)).empty());

   // A ticket of the sign-in page's flow is issued to the browser that
   // asks for it, in the same way: the supervisor's page asks with
   // credentials, and is answered by name.
   {
      auto       guest      = TestGuest::login(f.t);
      const auto supervisor = std::string{"https://supervisor.psibase.io"};
      f.link(guest);
      auto issued =
          f.as(guest).header("Origin", supervisor).post<HttpReply>("/ticket", RawJson{"{}"});
      REQUIRE(issued.status == HttpStatus::ok);
      auto ticket =
          psio::from_ijson<TicketReply>(std::string(issued.body.begin(), issued.body.end())).ticket;
      auto given = cookiesOf(issued);
      REQUIRE(given.size() == 1);
      auto cookie = given[0].substr(0, given[0].find(';'));
      CHECK(nameOf(cookie) == Fixture::ticketCookieName(ticket));
      CHECK(given[0].substr(cookie.size()) == attributes);
      CHECK(headerOf(issued, "access-control-allow-origin") == supervisor);
      CHECK(headerOf(issued, "access-control-allow-credentials") == "true");
      auto preflight = f.t.http(HttpRequestBuilder{XSignup::service}
                                    .header("Origin", supervisor)
                                    .header("Access-Control-Request-Method", "POST")
                                    .header("Access-Control-Request-Headers", "authorization")
                                    .request("OPTIONS", "/ticket"));
      CHECK(headerOf(preflight, "access-control-allow-origin") == supervisor);
      CHECK(headerOf(preflight, "access-control-allow-credentials") == "true");
      // No other origin is, and no other route of the sign-in page.
      auto elsewhere =
          f.as(guest).header("Origin", vaultOrigin).post<HttpReply>("/ticket", RawJson{"{}"});
      CHECK(headerOf(elsewhere, "access-control-allow-origin").empty());
      CHECK(headerOf(elsewhere, "access-control-allow-credentials").empty());
      auto status = f.as(guest).header("Origin", supervisor).get<HttpReply>("/status");
      CHECK(headerOf(status, "access-control-allow-credentials").empty());

      // Verified already (the guest has a link), and good only with its cookie.
      for (const std::string shownCookie : {std::string{}, mineCookie})
      {
         auto pending = f.t.asyncHttp(f.finaliseRequest(
             f.finaliseBody(ticket, "handed003", owner, active), vaultOrigin, shownCookie));
         auto answer  = pending.poll();
         REQUIRE(answer.has_value());
         CHECK(codeOf(*answer) == "other-browser");
      }
      CHECK(!f.taken("handed003"));
      CHECK(codeOf(f.t.http(f.finaliseRequest(f.finaliseBody(ticket), vaultOrigin, cookie))) ==
            "not-confirmed");
   }
}

TEST_CASE("x-signup: tickets whose provider step is not complete are bounded")
{
   Fixture f;
   f.configure(true);
   // As many as may be kept, and one more.
   auto first  = f.begun("x", "homepage", "/").ticket;
   auto second = f.begun("x", "homepage", "/").ticket;
   for (int i = 2; i < 4096; ++i)
      REQUIRE(f.begin("x", "homepage", "/").status == HttpStatus::ok);
   auto last = f.begun("x", "homepage", "/").ticket;
   // The one that would have expired first made room.
   CHECK(f.info(first).status == HttpStatus::notFound);
   CHECK(f.infoOf(second).state == "started");
   CHECK(f.infoOf(last).state == "started");
   // A ticket that is verified does not count: the development provider's
   // are, and the unverified ones stay.
   CHECK(f.infoOf(f.begun("dev", "homepage", "/").ticket).state == "verified");
   CHECK(f.infoOf(second).state == "started");
}

// ----------------------------------------------------------------------
// gofractally/psibase#2523: SIGNING UP IN SAFARI.
//
// Two faults, seen by hand in Safari, each with a test here that FAILS
// until the service is changed:
//
// 1. OVER PLAIN HTTP (a development chain at `*.localhost`), the first
//    page said "started in another browser" in the browser that began.
//    The service sets its cookies with `Secure` and the `__Host-` prefix
//    whatever the connection is. A browser that follows the cookie
//    standard ignores both over a connection that is not secure (RFC
//    6265bis, "Storage Model": a cookie with the Secure attribute, or a
//    name that begins `__Secure-` or `__Host-`, from a URL whose scheme is
//    not secure, is ignored). Chromium and Firefox make an exception for
//    localhost names; WebKit does not. The next request shows no cookie.
//
// 2. OVER HTTPS, the VAULT's page said it. The vault's page asks
//    `/finalise` from its own origin, with credentials, and the service
//    wants the ticket's cookie on that request. WebKit takes every host
//    under `.localhost` for a site of its own, so that request is
//    cross-site there, and Safari sends no cookie on a cross-site request
//    that is not a top-level navigation. How the ticket is bound to its
//    browser on a request that carries no cookie is a DESIGN CHOICE: two
//    alternatives are written below, each marked. Keep one.
// ----------------------------------------------------------------------
namespace
{
   // A development chain's name: the only kind the service answers over
   // plain http (see `originOf` in XSignup.cpp).
   const std::string localRoot        = "psibase.localhost";
   const std::string localOwnOrigin   = "http://x-signup." + localRoot;
   const std::string localVaultOrigin = "http://vault." + localRoot;

   // The tester's chain answers `psibase.io`. This has it answer the
   // development name too, as XAdmin's tests set a node's options.
   void serveLocalhostToo(Fixture& f)
   {
      HostConfigRow config{
          "psitest", std::format(R"({{"host":{{"hosts":["psibase.io","{}"]}}}})", localRoot)};
      tester::raw::checkoutSubjective(f.t.nativeHandle());
      f.t.kvPut(config.db, config.key(), config);
      check(tester::raw::commitSubjective(f.t.nativeHandle()), "Failed to commit changes");
      transactor<XHttp> xhttp{AccountNumber{}, XHttp::service};
      auto trace = tester::runAction(f.t.nativeHandle(), RunMode::rpc, true, xhttp.startSession());
      INFO(trace.error.value_or(""));
      REQUIRE(!trace.error);
   }

   bool hasAttribute(const std::string& setCookie, std::string_view attribute)
   {
      auto lower = [](std::string text)
      {
         std::ranges::transform(text, text.begin(), [](unsigned char c) { return std::tolower(c); });
         return text;
      };
      auto        all  = lower(setCookie);
      auto        want = lower(std::string{attribute});
      std::size_t pos  = all.find(';');
      while (pos != std::string::npos)
      {
         auto end  = all.find(';', pos + 1);
         auto part = all.substr(pos + 1, end == std::string::npos ? end : end - pos - 1);
         part.erase(0, part.find_first_not_of(' '));
         if (part == want || part.starts_with(want + "="))
            return true;
         pos = end;
      }
      return false;
   }

   // A browser on a connection that is NOT secure, keeping cookies as the
   // standard says: one with `Secure`, or whose name begins `__Secure-` or
   // `__Host-`, is ignored. (Safari, on `http://*.localhost`.)
   struct PlainBrowser
   {
      std::map<std::string, std::string> jar;
      std::vector<std::string>           ignored;

      void keep(const HttpReply& reply)
      {
         for (const auto& set : cookiesOf(reply))
         {
            auto pair  = set.substr(0, set.find(';'));
            auto eq    = pair.find('=');
            auto name  = pair.substr(0, eq);
            auto value = eq == std::string::npos ? std::string{} : pair.substr(eq + 1);
            if (hasAttribute(set, "Secure") || name.starts_with("__Host-") ||
                name.starts_with("__Secure-"))
               ignored.push_back(set);
            else if (value.empty() || hasAttribute(set, "Max-Age=0"))
               jar.erase(name);
            else
               jar[name] = value;
         }
      }
      std::string shown() const
      {
         std::string result;
         for (const auto& [name, value] : jar)
            result += (result.empty() ? "" : "; ") + name + "=" + value;
         return result;
      }
      // A request to the sign-up service at the development name, on the
      // tester's connection (which has no TLS), with what this browser holds
      HttpRequest request(const std::string& method,
                          const std::string& target,
                          const std::string& json,
                          const std::string& origin) const
      {
         std::vector<HttpHeader> headers;
         if (!origin.empty())
            headers.push_back({"Origin", origin});
         if (auto cookies = shown(); !cookies.empty())
            headers.push_back({"Cookie", cookies});
         return HttpRequest{.host        = "x-signup." + localRoot,
                            .method      = method,
                            .target      = target,
                            .contentType = json.empty() ? "" : "application/json",
                            .headers     = std::move(headers),
                            .body        = std::vector<char>(json.begin(), json.end())};
      }
   };
}  // namespace

// EXPECTED TO FAIL TODAY (gofractally/psibase#2523, the first fault).
TEST_CASE("x-signup: over a connection that is not secure, a sign-up's cookies are ones a "
          "browser keeps there",
          "[signup-2523]")
{
   Fixture f;
   Key     owner, active;
   f.configure(true);
   serveLocalhostToo(f);
   PlainBrowser browser;
   auto         ask = [&](const std::string& method, const std::string& target,
                  const std::string& json, const std::string& origin)
   {
      auto reply = f.t.http(browser.request(method, target, json, origin));
      browser.keep(reply);
      return reply;
   };

   // What the service sets, for a provider that answers at once and for
   // one with a page of its own (which has the round trip's cookie too).
   for (const std::string provider : {"x", "dev"})
   {
      INFO(provider);
      auto reply = ask("POST", "/begin",
                       std::format(R"({{"provider":"{}","app":"homepage","path":"/welcome"}})",
                                   provider),
                       localOwnOrigin);
      REQUIRE(reply.status == HttpStatus::ok);
      auto set = cookiesOf(reply);
      REQUIRE(set.size() == (provider == "x" ? std::size_t{2} : std::size_t{1}));
      for (const auto& cookie : set)
      {
         INFO(cookie.substr(0, cookie.find('=')) + cookie.substr(cookie.find(';')));
         // Nothing a browser ignores over plain http ...
         CHECK(!hasAttribute(cookie, "Secure"));
         CHECK(!cookie.starts_with("__Host-"));
         CHECK(!cookie.starts_with("__Secure-"));
         // ... and everything else as it is over https: this host's only,
         // read by no script, sent on a navigation back from a provider.
         CHECK(hasAttribute(cookie, "HttpOnly"));
         CHECK(hasAttribute(cookie, "SameSite=Lax"));
         CHECK(hasAttribute(cookie, "Path=/"));
         CHECK(!hasAttribute(cookie, "Domain"));
      }
   }
   CHECK(browser.ignored.empty());

   // The sign-up as that browser walks it: the name page is the page, the
   // page is told of its ticket, and the vault's page has the account
   // made. (Today: 303 to `/?...&provider_error=other-browser`.)
   auto reply = ask("POST", "/begin", R"({"provider":"dev","app":"homepage","path":"/welcome"})",
                    localOwnOrigin);
   REQUIRE(reply.status == HttpStatus::ok);
   auto begun = psio::from_ijson<BeginReply>(std::string(reply.body.begin(), reply.body.end()));
   auto page  = ask("GET", "/name?ticket=" + begun.ticket, "", "");
   CHECK(headerOf(page, "location") == "");
   CHECK(page.status == HttpStatus::ok);
   auto told = ask("POST", "/ticket/info", f.finaliseBody(begun.ticket), localOwnOrigin);
   INFO(std::string(told.body.begin(), told.body.end()));
   CHECK(told.status == HttpStatus::ok);
   {
      auto pending = f.t.asyncHttp(browser.request(
          "POST", "/finalise", f.finaliseBody(begun.ticket, "plainhttp1", owner, active),
          localVaultOrigin));
      auto answer = pending.poll();
      if (!answer)
      {
         f.poll();
         answer = pending.get();
      }
      auto lines = linesOf(*answer);
      CHECK(lines.back().code.value_or("") == "");
      CHECK(lines.back().created == true);
      CHECK(headerOf(*answer, "access-control-allow-origin") == localVaultOrigin);
   }
   CHECK(f.taken("plainhttp1"));

   // Another browser is still another browser: the ticket alone, with no
   // cookie, is told nothing and makes nothing.
   PlainBrowser other;
   auto         shown = f.t.http(other.request("GET", "/name?ticket=" + begun.ticket, "", ""));
   CHECK(shown.status == HttpStatus::seeOther);
   CHECK(headerOf(shown, "location").find("provider_error=other-browser") != std::string::npos);
}

// ALTERNATIVE A of two (gofractally/psibase#2523, the second fault). KEEP
// ONE OF A AND B. EXPECTED TO FAIL TODAY.
//
// THE VAULT'S PAGE PROVES THE BROWSER WITH A SECRET OF ITS OWN, WHICH A
// TOP-LEVEL NAVIGATION BOUND TO THE TICKET. A top-level navigation (GET)
// carries a SameSite=Lax cookie from any site, in every browser; a fetch
// from another site carries none in Safari. So the vault's page, before
// it asks anything, makes a secret, keeps it in its own storage, and
// sends the visitor through this host:
//
//   GET /hold?ticket=<ticket>&holder=<SHA-256 of the secret, hex>
//            &return=<the vault's page>
//
// which, from the browser that holds the ticket's cookie, records the
// hash on the ticket and redirects (303) to `return`; from any other, to
// the first page with `provider_error=other-browser`, recording nothing.
// `/finalise` then takes `"holder": <the secret>` in its body in place of
// the cookie. The secret is never in an address: a link made by somebody
// else carries a ticket whose holder is a secret this browser's vault
// does not have. (The names `/hold` and `holder` are this test's; the
// design is the point.)
TEST_CASE("x-signup: ALTERNATIVE A: the vault's page finalises with no cookie, by a secret a "
          "navigation bound to the ticket",
          "[signup-2523][signup-2523-a]")
{
   Fixture f;
   Key     owner, active;
   auto    begun = f.begun("dev", "homepage", "/welcome");
   auto    cookie = f.cookieOf(begun.ticket);
   REQUIRE(!cookie.empty());
   const std::string secret   = "c2VjcmV0LW9mLXRoZS12YXVsdC1wYWdlLTAwMDAwMDAwMDAw";
   auto              digest   = sha256(secret.data(), secret.size());
   const std::string holder   = hex(std::vector<char>(digest.begin(), digest.end()));
   const std::string vaultUrl = vaultOrigin + "/passkey.html?do=signup";
   auto hold = [&](const std::string& ticket, const std::string& hash, const std::string& shown)
   {
      auto client = f.t.http(XSignup::service);
      if (!shown.empty())
         client.header("Cookie", shown);
      return client.get<HttpReply>("/hold?ticket=" + ticket + "&holder=" + hash +
                                   "&return=https%3A%2F%2Fvault.psibase.io%2Fpasskey.html%3Fdo%3Dsignup");
   };
   auto withHolder = [&](const std::string& said, bool keys)
   {
      auto body = keys ? f.finaliseBody(begun.ticket, "holder001", owner, active)
                       : f.finaliseBody(begun.ticket);
      body.insert(body.size() - 1, std::format(R"(,"holder":"{}")", said));
      // (No cookie: the request is cross-site in the visitor's browser.)
      auto pending = f.t.asyncHttp(f.finaliseRequest(body, vaultOrigin, std::string{}));
      auto answer  = pending.poll();
      if (!answer)
      {
         f.poll();
         answer = pending.get();
      }
      return *answer;
   };

   // Before the navigation, and from a browser that does not hold the
   // ticket's cookie: nothing is bound.
   CHECK(codeOf(withHolder(secret, false)) == "other-browser");
   auto refused = hold(begun.ticket, std::string(64, 'a'), "");
   CHECK(refused.status == HttpStatus::seeOther);
   CHECK(headerOf(refused, "location").find("provider_error=other-browser") != std::string::npos);
   CHECK(codeOf(withHolder(secret, false)) == "other-browser");

   // The browser the ticket was issued to, by a navigation: back to the
   // vault's page, and to no other address.
   auto bound = hold(begun.ticket, holder, cookie);
   REQUIRE(bound.status == HttpStatus::seeOther);
   CHECK(headerOf(bound, "location") == vaultUrl);
   // One holder to a ticket: a second navigation does not replace it.
   hold(begun.ticket, std::string(64, 'b'), cookie);

   // The vault's page, with no cookie and the secret: where the sign-up
   // stands, and then the account. With no secret, or another: nothing.
   CHECK(codeOf(withHolder(std::string(48, 'A'), true)) == "other-browser");
   CHECK(codeOf(f.t.http(f.finaliseRequest(f.finaliseBody(begun.ticket), vaultOrigin,
                                           std::string{}))) == "other-browser");
   CHECK(!f.taken("holder001"));
   CHECK(codeOf(withHolder(secret, false)) == "not-confirmed");
   auto lines = linesOf(withHolder(secret, true));
   CHECK(lines.back().created == true);
   CHECK(lines.back().account == "holder001");
}

// ALTERNATIVE B of two (gofractally/psibase#2523, the second fault). KEEP
// ONE OF A AND B. EXPECTED TO FAIL TODAY.
//
// THE REQUEST THAT NEEDS THE COOKIE IS MADE BY THIS HOST'S OWN PAGE. The
// vault's page makes the passkey and the keys and sends the visitor, by a
// top-level navigation, to a page of this host with the two PUBLIC keys
// and the name; that page asks `/finalise`, same-origin, where the cookie
// is always sent, and sends the visitor back to the vault's page. So
// `/finalise` answers this host's own pages, with the ticket's cookie.
// (Today it answers the vault's origin only, and the list of origins it
// refuses in "finalise answers the vault's pages only" names this one:
// that line goes if B is kept.)
TEST_CASE("x-signup: ALTERNATIVE B: the service's own page finalises, with the ticket's cookie",
          "[signup-2523][signup-2523-b]")
{
   Fixture f;
   Key     owner, active;
   auto    begun = f.begun("dev", "homepage", "/welcome");
   REQUIRE(!f.cookieOf(begun.ticket).empty());

   // Without the cookie, as from any other browser: nothing.
   {
      auto reply = f.t.http(f.finaliseRequest(
          f.finaliseBody(begun.ticket, "ownpage01", owner, active), ownOrigin, std::string{}));
      REQUIRE(reply.status == HttpStatus::ok);
      CHECK(codeOf(reply) == "other-browser");
      CHECK(!f.taken("ownpage01"));
   }
   // With it (the fixture's browser shows the ticket's cookie).
   auto pending = f.t.asyncHttp(
       f.finaliseRequest(f.finaliseBody(begun.ticket, "ownpage01", owner, active), ownOrigin));
   auto answer = pending.poll();
   if (!answer)
   {
      f.poll();
      answer = pending.get();
   }
   auto lines = linesOf(*answer);
   CHECK(lines.back().created == true);
   CHECK(lines.back().account == "ownpage01");
   // A same-origin answer needs no CORS grant, and gives none.
   CHECK(headerOf(*answer, "access-control-allow-origin").empty());
}
