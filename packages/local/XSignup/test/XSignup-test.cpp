// x-signup, as much of it as the base system can test: the encrypted
// account lists, the service's own pages, a sign-up's first steps (its
// ticket, the provider's round trip, the bound on tickets), the providers'
// secrets, the configuration, and a host that signs invitations: its
// settings, what closes it, the hand-off and the invitation it signs. The
// chain these cases run on has no billing service, and a stand-in
// (InviteStub) for the invite service.
//
// NOT TESTED HERE: the recovery partner's tie, the inviting account acting
// for a user who signs in again, which rests on an account that a provider
// identity's record names. tools/basesdk/untested-in-the-base.txt lists it.
#include <services/local/XSignup.hpp>

#include <algorithm>
#include <array>
#include <catch2/catch_test_macros.hpp>
#include <chrono>
#include <map>
#include <memory>
#include <psio/json_value.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/base64.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/storedCode.hpp>
#include <psibase/testerApi.hpp>
#include <psibase/verifier.hpp>
#include <services/local/XAdmin.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthNone.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/PrivateKeyInfo.hpp>
#include <services/system/SetCode.hpp>
#include <services/system/Spki.hpp>
#include <services/system/VerifyR1.hpp>
#include "Guest.hpp"
#include "InviteStub.hpp"

using namespace psibase;
using namespace LocalService;
using namespace SystemService;
using AuthSig::SubjectPublicKeyInfo;
using TestGuest::Guest;

namespace
{
   // The account that invites
   const auto inviter = AccountNumber{"signupsvc"};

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
      PSIO_REFLECT(Status, open, providers, guest, recovery, inviter, host)
   };
   struct InviterInfo
   {
      AccountNumber account;
      std::string   key;
      bool          ready;
      PSIO_REFLECT(InviterInfo, account, key, ready)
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
   struct ErrorBody
   {
      std::string                error;
      std::optional<std::string> code;
      PSIO_REFLECT(ErrorBody, error, code)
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

   std::string errorOf(const HttpReply& reply)
   {
      if (reply.contentType != "application/json" || reply.status == HttpStatus::ok)
         return textOf(reply);
      return psio::from_ijson<ErrorBody>(textOf(reply)).error;
   }

   struct HostSettings
   {
      bool                       open     = true;
      std::optional<std::string> service  = "invite";
      std::optional<std::string> campaign = "campaign1";
      std::optional<std::pair<std::uint32_t, std::uint32_t>> perIdentity = std::pair{3u, 3600u};
      std::optional<std::pair<std::uint32_t, std::uint32_t>> inAll       = std::pair{100u, 3600u};

      std::string members() const
      {
         auto out = std::format(R"("open":{},"dev_provider":true)", open ? "true" : "false");
         if (service)
            out += std::format(R"(,"invite_service":"{}")", *service);
         if (campaign)
            out += std::format(R"(,"campaign":"{}")", *campaign);
         if (perIdentity)
            out += std::format(R"(,"max_per_identity":{},"identity_window_seconds":{})",
                               perIdentity->first, perIdentity->second);
         if (inAll)
            out += std::format(R"(,"max_in_all":{},"all_window_seconds":{})", inAll->first,
                               inAll->second);
         return out;
      }
   };

   // A node on the chain every test shares, set as a host that signs
   // invitations: nothing bills there, and the invite service is a
   // stand-in (InviteStub).
   struct Fixture
   {
      std::unique_ptr<DefaultTestChain> chain;
      DefaultTestChain&                 t;

      explicit Fixture(const HostSettings& settings = {})
          : chain(std::make_unique<DefaultTestChain>()), t(*chain)
      {
         // The service signs from the head block's time: the chain's time
         // is the tester's own, nowhere near the wall clock.
         nextBlock();
         t.addService<TestService::InviteStub>("InviteStub.wasm");
         nextBlock();
         configure(settings.members());
         auto info = t.http(XSignup::service).get<InviterInfo>("/inviter");
         REQUIRE(info.account == inviter);
         REQUIRE(!info.ready);
      }

      // Starts a block, a second after the last. The service dates the
      // transactions it issues from the time of the head block, not from
      // the wall clock, and they are valid for eight seconds after it
      // (gofractally/psibase#2512): the block that takes one must be the
      // next few, so a block is started only for a transaction.
      void nextBlock() { t.startBlock(); }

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
         configure(HostSettings{.open = open}.members() +
                   R"(,"providers":[{"name":"x","client_id":"cid"}])");
         t.setVaultSecret("x-signup.x", "sec");
      }

      template <typename F>
      void subjective(F&& change)
      {
         tester::raw::checkoutSubjective(t.nativeHandle());
         change();
         check(tester::raw::commitSubjective(t.nativeHandle()), "Failed to commit changes");
      }

      std::size_t ticketRows()
      {
         std::size_t rows = 0;
         subjective(
             [&]
             {
                for (auto row : XSignup{}.open<SignupTicketTable>().getIndex<0>())
                {
                   (void)row;
                   ++rows;
                }
             });
         return rows;
      }

      std::size_t linkRows()
      {
         std::size_t rows = 0;
         subjective(
             [&]
             {
                for (auto row : XSignup{}.open<SignupLinkTable>().getIndex<0>())
                {
                   (void)row;
                   ++rows;
                }
             });
         return rows;
      }

      auto as(const Guest& guest) { return t.http(XSignup::service).auth_bearer(guest.token); }

      Status status(const Guest& guest) { return as(guest).get<Status>("/status"); }
      Status status() { return t.http(XSignup::service).get<Status>("/status"); }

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
   };
}  // namespace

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

TEST_CASE("x-signup: the service's own pages")
{
   Fixture f;
   auto    get = [&](const std::string& path)
   { return f.t.http(XSignup::service).get<HttpReply>(path); };
   const std::string policy =
       "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src data:; "
       "form-action 'none'; frame-ancestors 'none'; base-uri 'none'";

   using Pairs = std::vector<std::pair<std::string, std::string>>;
   for (const std::string path : {"/", "/?app=homepage&path=%2F"})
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
      CHECK(text.find("src=\"/how.js\"") != std::string::npos);
      CHECK(text.find("href=\"/signup.css\"") != std::string::npos);
   }
   for (const auto& [path, type] : Pairs{{"/how.js", "text/javascript"},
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
   CHECK(textOf(get("/how.js")).find("\"/begin\"") != std::string::npos);
   for (const auto& path : {std::string{"/ready"}, std::string{"/ready?ticket=abc"},
                            "/ready?ticket=" + std::string(43, 'A')})
   {
      INFO(path);
      auto reply = get(path);
      CHECK(reply.status == HttpStatus::seeOther);
      CHECK(headerOf(reply, "location") == "/");
      CHECK(reply.body.empty());
   }
   CHECK(f.t.http(XSignup::service).post<HttpReply>("/ready", RawJson{"{}"}).status ==
         HttpStatus::methodNotAllowed);
   CHECK(get("/ready.js").status == HttpStatus::notFound);
   CHECK(get("/arrival?invite=1").status == HttpStatus::notFound);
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
   for (const std::string origin :
        {"", "https://vault.psibase.io", "https://supervisor.psibase.io", "https://psibase.io",
         "https://invite.psibase.io", "http://x-signup.psibase.io",
         "https://x-signup.psibase.io:8080", "https://x-signup.psibase.io.evil.example"})
   {
      INFO(origin);
      CHECK(f.own("/begin", R"({"provider":"dev"})", origin).status == HttpStatus::forbidden);
      CHECK(f.own("/ticket/info", f.ticketBody(begun.ticket), origin).status ==
            HttpStatus::forbidden);
   }

   // What is no way this node offers, and what is no request
   CHECK(f.begin("nobody").status == HttpStatus::notFound);
   CHECK(f.own("/begin", "nonsense").status == HttpStatus::badRequest);

   // A ticket that is not known
   CHECK(f.info(std::string(43, 'A')).status == HttpStatus::notFound);
   CHECK(f.info("abc").status == HttpStatus::notFound);
   CHECK(f.own("/ticket/info", "{}").status == HttpStatus::badRequest);

   // A node that has stopped inviting begins none.
   f.configureProvider(false);
   reply = f.begin("dev");
   CHECK(reply.status == HttpStatus::forbidden);
   CHECK(errorOf(reply).find("isn't inviting new accounts") != std::string::npos);
   // What was begun can still be asked about.
   CHECK(f.infoOf(begun.ticket).state == "verified");
}

namespace
{
   // GET /secrets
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
   f.configure(HostSettings{}.members() + R"(,"providers":[{"name":"x","client_id":"cid"}])");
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
      f.configure(HostSettings{}.members() + R"(,"providers":[{"name":"x","client_id":"cid"}])");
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

   {
      auto client = f.t.http(XSignup::service);
      client.header("Cookie", f.cookieOf(begun.ticket));
      auto reply = client.get<HttpReply>("/ready?ticket=" + begun.ticket);
      CHECK(reply.status == HttpStatus::seeOther);
      CHECK(headerOf(reply, "location") == back + "unknown");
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

// WHETHER A NAME IS TAKEN, FOR A SUB-ACCOUNT (gofractally/psibase#3612).
// `/check_name` says a name is taken where the name an account's number is
// written with is that text (services/system/Accounts.hpp, numberedName):
// for a sub-account its primary's name, `+` and its number, whatever label
// it has. A sub-account's row does not hold its primary's name, which is
// read in the primary's row.
//
// Fails where a sub-account that exists is said not to be taken (the
// row's own name read as the primary's: once the sub-account is named
// after another account, `qsubd`, that is the text of THAT account's
// sub-account), and where one that does not exist is said to be.
namespace
{
   // The action of accounts that names a sub-account, which the service's
   // C++ class does not declare (the C++ build of accounts has none)
   struct SubNames
   {
      static constexpr auto service = Accounts::service;

      void setSubName(AccountNumber child, std::string label) {}
   };
   PSIO_REFLECT(SubNames, method(setSubName, child, attr(label, utf8)))
}  // namespace

TEST_CASE("x-signup: the name of a sub-account that exists is taken")
{
   Fixture f;
   f.nextBlock();
   const auto direct = f.t.addAccount("qsuba");
   const auto hashed = f.t.addAccount("qsubbbbbbbbbbbbbbbbbbbbb");
   // Another account: the sub-accounts below are named after it
   (void)f.t.addAccount("qsubd");
   REQUIRE(!direct.isHashed());
   REQUIRE(hashed.isHashed());

   // (`+` is written %2B in a query)
   auto taken = [&](const std::string& name)
   {
      auto reply = f.t.http(XSignup::service).get<HttpReply>("/check_name?name=" + name);
      INFO(name << ": " << static_cast<int>(reply.status) << " " << textOf(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      auto answer = psio::from_ijson<psio::json_value>(textOf(reply));
      auto said   = answer.find("taken");
      REQUIRE(said != nullptr);
      REQUIRE(said->as_bool() != nullptr);
      return *said->as_bool();
   };
   auto all = [&]
   {
      CHECK(taken("qsuba"));
      CHECK(taken("qsuba%2B2"));
      CHECK(taken("qsubbbbbbbbbbbbbbbbbbbbb"));
      CHECK(taken("qsubbbbbbbbbbbbbbbbbbbbb%2B2"));
      CHECK(taken("qsubd"));
      CHECK(!taken("qsuba%2B3"));
      CHECK(!taken("qsubbbbbbbbbbbbbbbbbbbbb%2B3"));
      // (the other account has no sub-account 2, named or not)
      CHECK(!taken("qsubd%2B2"));
      CHECK(!taken("qsubz"));
   };

   for (auto primary : {direct, hashed})
      REQUIRE(f.t.from(primary)
                  .to<Accounts>()
                  .newAccount(AccountNumber{primary, std::uint8_t{2}}, AuthNone::service,
                              NewAccountMode::requireNew)
                  .succeeded());
   all();
   // Named after the other account: nothing of the answers changes
   for (auto primary : {direct, hashed})
      REQUIRE(f.t.from(primary)
                  .to<SubNames>()
                  .setSubName(AccountNumber{primary, std::uint8_t{2}}, "qsubd")
                  .succeeded());
   all();
}

namespace
{
   const auto stub = TestService::InviteStub::service;

   struct IssuerInfo
   {
      bool                         ready;
      std::string                  why;
      std::optional<AccountNumber> invite_service;
      std::optional<AccountNumber> campaign;
      std::vector<char>            key;
      PSIO_REFLECT(IssuerInfo, ready, why, invite_service, campaign, key)
   };
   struct Opening
   {
      bool        open;
      std::string why;
      PSIO_REFLECT(Opening, open, why)
   };
   // What `POST /admin-login/token` of the admin host answers
   struct PageToken
   {
      std::string   token;
      std::uint32_t expires;
      PSIO_REFLECT(PageToken, token, expires)
   };
   // The admin host's own pages
   const std::string adminOrigin = "https://" + XAdmin::service.str() + ".psibase.io";

   const std::string lockedWords =
       "Sign-up is not available right now: this node is waiting for its administrator to sign "
       "in.";
}  // namespace

TEST_CASE("x-signup: a host that signs invitations is closed, and says why, while it lacks "
          "something for it")
{
   Fixture f;
   auto    issuer     = [&] { return f.t.http(XSignup::service).get<IssuerInfo>("/issuer"); };
   auto    opening    = [&] { return f.t.http(XSignup::service).get<Opening>("/status"); };
   auto    beginsNone = [&](const std::string& sentence)
   {
      auto tickets = f.ticketRows();
      auto links   = f.linkRows();
      auto begun   = f.begin("dev");
      CHECK(begun.status == HttpStatus::serviceUnavailable);
      CHECK(errorOf(begun) == sentence);
      CHECK(cookiesOf(begun).empty());
      CHECK(f.ticketRows() == tickets);
      CHECK(f.linkRows() == links);
   };
   auto closedWith = [&](const HostSettings& settings, const std::string& sentence)
   {
      INFO(sentence);
      f.configure(settings.members());
      auto told = opening();
      CHECK(!told.open);
      CHECK(told.why == sentence);
      beginsNone(sentence);
      auto shown = issuer();
      CHECK(!shown.ready);
      CHECK(shown.why == sentence);
   };
   // AN ADMINISTRATOR WHILE THE VAULT IS LOCKED. The tester's own
   // connection is a test node's socket, which is an administrator's only
   // while the vault is unlocked. What makes an administrator on any node
   // needs no vault: here, the token the admin host gives its page for the
   // node's other services. It is asked for while the vault is unlocked
   // and shown as the page shows it, with the admin host's Origin.
   auto pageToken = [&]
   {
      HttpRequestBuilder page{XAdmin::service};
      page.header("Origin", adminOrigin);
      auto reply = f.t.http(page.request("POST", "/admin-login/token"));
      REQUIRE(reply.status == HttpStatus::ok);
      return psio::from_ijson<PageToken>(textOf(reply)).token;
   };
   auto issuerAsPage = [&](const std::string& token)
   {
      HttpRequestBuilder page{XSignup::service};
      page.header("Origin", adminOrigin);
      page.header("Authorization", "Bearer padm." + token);
      auto reply = f.t.http(page.get("/issuer"));
      INFO(textOf(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      return unpackReply<IssuerInfo>(std::move(reply));
   };

   const std::string noService =
       "Sign-up by invitation is closed: this host has no invite service set.";
   f.configure(R"("open":true,"dev_provider":true)");
   auto unset = issuer();
   CHECK(!unset.ready);
   CHECK(unset.why == noService);
   {
      auto told = opening();
      CHECK(!told.open);
      CHECK(told.why == noService);
   }
   beginsNone(noService);
   CHECK(!unset.invite_service);
   CHECK(!unset.campaign);
   REQUIRE(unset.key.size() == 65);
   CHECK(unset.key[0] == 0x04);
   {
      SubjectPublicKeyInfo inviterKey{AuthSig::parseSubjectPublicKeyInfo(
          f.t.http(XSignup::service).get<InviterInfo>("/inviter").key)};
      auto point = verifier::ecPoint(inviterKey.data, KeyType::secp256r1);
      REQUIRE(point.size() == 65);
      CHECK((std::vector<char>(point.begin(), point.end()) != unset.key));
   }

   closedWith(HostSettings{.service = "elsewhere"},
              "Sign-up by invitation is closed: the invite service this host is set to use, "
              "elsewhere, is not on this network.");

   f.configure(HostSettings{}.members());
   {
      auto told = opening();
      CHECK(told.open);
      CHECK(told.why.empty());
      auto shown = issuer();
      CHECK(shown.ready);
      CHECK(shown.why.empty());
      REQUIRE(shown.invite_service);
      CHECK(*shown.invite_service == stub);
      REQUIRE(shown.campaign);
      CHECK(*shown.campaign == AccountNumber{"campaign1"});
      CHECK((shown.key == unset.key));
      CHECK(f.begin("dev").status == HttpStatus::ok);
   }

   closedWith(HostSettings{.campaign = std::nullopt},
              "Sign-up by invitation is closed: this host has no campaign set to issue "
              "invitations for.");
   closedWith(HostSettings{.perIdentity = std::nullopt},
              "Sign-up by invitation is closed: this host's limits on invitations are not set.");
   const std::string noLimits =
       "Sign-up by invitation is closed: this host's limits on invitations are not set.";
   closedWith(HostSettings{.inAll = std::nullopt}, noLimits);
   f.t.lockVault();
   CHECK(opening().why == noLimits);
   beginsNone(noLimits);
   f.t.unlockVault();

   f.configure(HostSettings{.open = false}.members());
   {
      auto told = opening();
      CHECK(!told.open);
      CHECK(told.why.empty());
      CHECK(f.begin("dev").status == HttpStatus::forbidden);
   }

   f.configure(HostSettings{}.members());
   REQUIRE(opening().open);
   const auto token = pageToken();
   {
      // (With the vault unlocked the page's token is answered as the
      // tester's own connection is.)
      auto shown = issuerAsPage(token);
      CHECK(shown.ready);
      CHECK((shown.key == unset.key));
   }
   f.t.lockVault();
   {
      auto told = opening();
      CHECK(!told.open);
      CHECK(told.why == lockedWords);
      beginsNone(lockedWords);
      auto shown = issuerAsPage(token);
      CHECK(!shown.ready);
      CHECK(shown.why == lockedWords);
      CHECK(shown.key.empty());
      REQUIRE(shown.invite_service);
      CHECK(*shown.invite_service == stub);
      REQUIRE(shown.campaign);
      CHECK(*shown.campaign == AccountNumber{"campaign1"});
   }
   f.t.unlockVault();
   CHECK(opening().open);
   {
      auto shown = issuer();
      CHECK(shown.ready);
      CHECK((shown.key == unset.key));
   }

   CHECK(textOf(f.t.http(XSignup::service).get<HttpReply>("/how.js"))
             .find("whyClosedWords(status)") != std::string::npos);
}

TEST_CASE("x-signup: the settings of a host that signs invitations are absent until set, and "
          "refused where they are not in form")
{
   Fixture f;
   auto    put = [&](const std::string& json)
   { return f.t.http(XSignup::service).put<HttpReply>("/config", RawJson{json}); };
   auto config = [&]
   {
      auto reply = f.t.http(XSignup::service).get<HttpReply>("/config");
      REQUIRE(reply.status == HttpStatus::ok);
      return psio::from_ijson<psio::json_value>(textOf(reply));
   };
   auto noneSet = [&]
   {
      auto said = config();
      for (const std::string name :
           {"invite_service", "campaign", "max_per_identity", "identity_window_seconds",
            "max_in_all", "all_window_seconds"})
      {
         INFO(name);
         const auto* value = said.find(name);
         CHECK((!value || (!value->as_string() && !value->as_number())));
      }
   };
   REQUIRE(put(R"({"inviter":"signupsvc"})").status == HttpStatus::ok);
   noneSet();

   struct Wrong
   {
      std::string              json;
      std::vector<std::string> says;
   };
   for (const auto& wrong :
        {Wrong{R"({"invite_service":"Not An Account!"})",
               {"`invite_service`", "Not An Account!", "account"}},
         Wrong{R"({"campaign":7})", {"`campaign`", "account"}},
         Wrong{R"({"max_per_identity":-1})", {"`max_per_identity`", "whole number"}},
         Wrong{R"({"identity_window_seconds":"long"})",
               {"`identity_window_seconds`", "whole number"}},
         Wrong{R"({"max_in_all":-1})", {"`max_in_all`", "whole number"}},
         Wrong{R"({"all_window_seconds":"long"})", {"`all_window_seconds`", "whole number"}},
         Wrong{R"({"max_per_identity":3})",
               {"`max_per_identity`", "`identity_window_seconds`", "together"}},
         Wrong{R"({"identity_window_seconds":60})",
               {"`max_per_identity`", "`identity_window_seconds`", "together"}},
         Wrong{R"({"max_in_all":3})", {"`max_in_all`", "`all_window_seconds`", "together"}},
         Wrong{R"({"all_window_seconds":60})",
               {"`max_in_all`", "`all_window_seconds`", "together"}},
         Wrong{R"({"max_per_identity":3,"identity_window_seconds":0})",
               {"`identity_window_seconds` is 1 or more."}},
         Wrong{R"({"max_in_all":3,"all_window_seconds":0})",
               {"`all_window_seconds` is 1 or more."}},
         Wrong{R"({"max_per_identity":0,"identity_window_seconds":60})",
               {"`max_per_identity` is 1 or more."}},
         Wrong{R"({"max_in_all":0,"all_window_seconds":60})", {"`max_in_all` is 1 or more."}}})
   {
      INFO(wrong.json);
      auto reply = put(wrong.json);
      CHECK(reply.status == HttpStatus::badRequest);
      auto said = textOf(reply);
      INFO(said);
      for (const auto& part : wrong.says)
         CHECK(said.find(part) != std::string::npos);
   }
   noneSet();

   REQUIRE(put(R"({"inviter":"signupsvc",)" + HostSettings{}.members() + "}").status ==
           HttpStatus::ok);
   {
      auto said = config();
      auto text = [&](std::string_view name)
      {
         const auto* value = said.find(name);
         return value && value->as_string() ? std::string{*value->as_string()} : std::string{};
      };
      auto number = [&](std::string_view name)
      {
         const auto* value = said.find(name);
         auto n = value && value->as_number() ? value->as_number()->as_uint64() : std::nullopt;
         return n ? static_cast<std::int64_t>(*n) : std::int64_t{-1};
      };
      CHECK(text("invite_service") == "invite");
      CHECK(text("campaign") == "campaign1");
      CHECK(number("max_per_identity") == 3);
      CHECK(number("identity_window_seconds") == 3600);
      CHECK(number("max_in_all") == 100);
      CHECK(number("all_window_seconds") == 3600);
   }

   REQUIRE(put(R"({"inviter":"signupsvc"})").status == HttpStatus::ok);
   noneSet();
}

namespace
{
   const std::string handoffAt    = "https://home.psibase.io/@invite/i/new#host=";
   const std::string inviteOrigin = "https://invite.psibase.io";

   struct RawBody
   {
      std::vector<char> bytes;
      std::string       contentType() const { return "application/octet-stream"; }
      std::vector<char> body() const { return bytes; }
   };

   // SAFETY: A HAND-OFF VALUE IS NEVER HANDED TO INFO, CHECK OR REQUIRE AS A
   // VALUE, and neither is an address that may hold one: a check that
   // failed would print it. Such a check is of a bool.
   struct HostFixture : Fixture
   {
      explicit HostFixture(const HostSettings& settings = {}) : Fixture(settings) {}

      HttpReply ready(const std::string& ticket, bool showCookie = true)
      {
         HttpRequestBuilder builder{XSignup::service};
         builder.header("X-Forwarded-Proto", "https");
         if (auto cookie = cookieOf(ticket); showCookie && !cookie.empty())
            builder.header("Cookie", cookie);
         auto reply = t.http(builder.get("/ready?ticket=" + ticket));
         keep(reply);
         return reply;
      }

      static std::optional<std::string> handoffOf(const HttpReply&   reply,
                                                  const std::string& at = handoffAt)
      {
         auto location = headerOf(reply, "location");
         if (reply.status != HttpStatus::seeOther || !location.starts_with(at))
            return std::nullopt;
         return tryFromBase64Url(location.substr(at.size()));
      }

      std::string handedOff(const std::string& ticket)
      {
         auto value = handoffOf(ready(ticket));
         REQUIRE(value.has_value());
         REQUIRE(value->size() == 32);
         return *value;
      }

      std::string newHandoff() { return handedOff(begun("dev").ticket); }

      static bool goesBack(const HttpReply& reply, const std::string& problem)
      {
         return reply.status == HttpStatus::seeOther &&
                headerOf(reply, "location") == "/?provider_error=" + problem;
      }

      BeginReply begunAs(const std::string& subject)
      {
         auto again = begun("dev");
         subjective(
             [&]
             {
                auto table = XSignup{}.open<SignupTicketTable>();
                auto row   = table.get(again.ticket);
                check(row.has_value(), "no such ticket");
                row->subject = subject;
                table.put(*row);
             });
         return again;
      }

      std::uint32_t madeFor(const std::string& subject)
      {
         std::uint32_t made = 0;
         subjective(
             [&]
             {
                auto row =
                    XSignup{}.open<SignupLinkTable>().get(std::tuple{std::string{"dev"}, subject});
                check(row.has_value(), "no such identity");
                made = row->made;
             });
         return made;
      }

      std::vector<SignupHandoff> handoffs()
      {
         std::vector<SignupHandoff> rows;
         subjective(
             [&]
             {
                for (auto row : XSignup{}.open<SignupHandoffTable>().getIndex<0>())
                   rows.push_back(std::move(row));
             });
         return rows;
      }

      std::uint32_t countOfAll()
      {
         std::uint32_t result = 0;
         subjective(
             [&]
             {
                result = XSignup{}
                             .open<SignupHandoffCountTable>()
                             .get({})
                             .value_or(SignupHandoffCount{})
                             .in_window;
             });
         return result;
      }

      void ageIdentityWindow(const std::string& subject, std::chrono::seconds by)
      {
         subjective(
             [&]
             {
                auto table = XSignup{}.open<SignupLinkTable>();
                auto row   = table.get(std::tuple{std::string{"dev"}, subject});
                check(row.has_value(), "no such identity");
                row->window -= by;
                table.put(*row);
             });
      }

      void ageWindowOfAll(std::chrono::seconds by)
      {
         subjective(
             [&]
             {
                auto table = XSignup{}.open<SignupHandoffCountTable>();
                auto row   = table.get({});
                check(row.has_value(), "no count of all");
                row->window -= by;
                table.put(*row);
             });
      }

      void expireTicket(const std::string& ticket)
      {
         subjective(
             [&]
             {
                auto table = XSignup{}.open<SignupTicketTable>();
                auto row   = table.get(ticket);
                check(row.has_value(), "no such ticket");
                row->expires = std::chrono::time_point_cast<MicroSeconds>(
                                   std::chrono::system_clock::now()) -
                               std::chrono::seconds(1);
                table.put(*row);
             });
      }

      void expireHandoff(const std::string& value)
      {
         subjective(
             [&]
             {
                auto table = XSignup{}.open<SignupHandoffTable>();
                auto row   = table.get(sha256(value.data(), value.size()));
                check(row.has_value(), "no such hand-off");
                row->expires = std::chrono::time_point_cast<MicroSeconds>(
                                   std::chrono::system_clock::now()) -
                               std::chrono::seconds(1);
                table.put(*row);
             });
      }

      std::size_t spentHandoffs()
      {
         std::size_t spent = 0;
         for (const auto& row : handoffs())
            spent += row.spent ? 1 : 0;
         return spent;
      }

      std::uint32_t stubCalls()
      {
         std::uint32_t made = 0;
         subjective(
             [&]
             {
                made = TestService::InviteStub{}
                           .open<TestService::InviteStubCallsTable>()
                           .get({})
                           .value_or(TestService::InviteStubCalls{})
                           .made;
             });
         return made;
      }

      HttpReply ask(const std::string&                  handoff,
                    const std::array<std::uint8_t, 65>& key,
                    const std::string&                  origin = inviteOrigin)
      {
         HttpRequestBuilder builder{XSignup::service};
         if (!origin.empty())
            builder.header("Origin", origin);
         return t.http(builder.post(
             "/invite", PsszBody{SignupInvitationRequest{
                            std::vector<char>(handoff.begin(), handoff.end()), key}}));
      }

      HttpReply askRaw(std::vector<char> bytes)
      {
         HttpRequestBuilder builder{XSignup::service};
         builder.header("Origin", inviteOrigin);
         return t.http(builder.post("/invite", RawBody{std::move(bytes)}));
      }

      HttpReply preflight(const std::string& origin)
      {
         HttpRequestBuilder builder{XSignup::service};
         builder.header("Origin", origin);
         builder.header("Access-Control-Request-Method", "POST");
         builder.header("Access-Control-Request-Headers", "content-type");
         return t.http(builder.request("OPTIONS", "/invite"));
      }

      // SAFETY: NEITHER THE STATEMENT NOR THE SIGNATURE OF AN ANSWER IS
      // HANDED TO INFO, CHECK OR REQUIRE AS A VALUE. Nothing if the answer
      // is not the record.
      static std::optional<SignupInvitation> invitationOf(const HttpReply& reply)
      {
         if (reply.status != HttpStatus::ok || reply.contentType != "application/octet-stream" ||
             !psio::validate_pssz<SignupInvitation>(std::span<const char>{reply.body}).ok())
            return std::nullopt;
         return psio::from_pssz<SignupInvitation>(reply.body);
      }

      static std::optional<TestService::InviteStubAsked> sentTo(const SignupInvitation& made)
      {
         if (!psio::validate_pssz<TestService::InviteStubAsked>(
                  std::span<const char>{made.statement})
                  .ok())
            return std::nullopt;
         return psio::from_pssz<TestService::InviteStubAsked>(made.statement);
      }

      bool verifies(AccountNumber                    asker,
                    const Checksum256&               digest,
                    const std::vector<std::uint8_t>& point,
                    const std::vector<char>&         signature)
      {
         const auto        alg = verifier::algorithm(KeyType::secp256r1);
         std::vector<char> der;
         der.push_back(0x30);
         der.push_back(static_cast<char>(alg.size() + 3 + point.size()));
         der.insert(der.end(), alg.begin(), alg.end());
         der.push_back(0x03);
         der.push_back(static_cast<char>(point.size() + 1));
         der.push_back(0x00);
         der.insert(der.end(), point.begin(), point.end());
         const auto code = t.codeHashOf(VerifyR1::service);
         check(code.has_value(), "no verify-r1 on this chain");
         nextBlock();
         auto trace = t.pushTransaction(t.makeTransaction(
             {transactor<VerifyR1>{asker, VerifyR1::service}.verifySys(digest, Claim{*code, der},
                                                                       signature)}));
         return !trace.error;
      }
   };

   std::array<std::uint8_t, 65> temporaryKey(std::uint8_t marker = 0x11)
   {
      std::array<std::uint8_t, 65> key;
      key.fill(0x22);
      key[0] = 0x04;
      key[1] = marker;
      return key;
   }

   Checksum256 stubDigest(const std::vector<char>& statement)
   {
      std::vector<char> hashed(TestService::InviteStub::digestTag.begin(),
                               TestService::InviteStub::digestTag.end());
      hashed.insert(hashed.end(), statement.begin(), statement.end());
      return sha256(hashed.data(), hashed.size());
   }
}  // namespace

TEST_CASE("x-signup: on a host that signs invitations the provider round trip ends in a "
          "hand-off to the invite service's app")
{
   HostFixture f;
   auto        begun = f.begun("dev");
   CHECK(f.infoOf(begun.ticket).state == "verified");

   auto reply = f.ready(begun.ticket);
   REQUIRE(reply.status == HttpStatus::seeOther);
   auto location = headerOf(reply, "location");
   REQUIRE(location.starts_with(handoffAt));
   CHECK(location.size() == handoffAt.size() + 43);
   CHECK(location.find('?') == std::string::npos);
   CHECK(location.find(begun.ticket) == std::string::npos);
   CHECK(location.find("developer") == std::string::npos);
   CHECK(headerOf(reply, "referrer-policy") == "no-referrer");
   CHECK(headerOf(reply, "cache-control") == "no-store");
   auto value = HostFixture::handoffOf(reply);
   REQUIRE(value.has_value());
   REQUIRE(value->size() == 32);
   {
      auto rows = f.handoffs();
      REQUIRE(rows.size() == 1);
      CHECK((rows[0].hash == sha256(value->data(), value->size())));
      CHECK(rows[0].provider == "dev");
      CHECK((rows[0].subject == begun.ticket));
      CHECK(!rows[0].spent);
      auto now =
          std::chrono::time_point_cast<MicroSeconds>(std::chrono::system_clock::now());
      CHECK((rows[0].expires > now + std::chrono::minutes(9)));
      CHECK((rows[0].expires <= now + std::chrono::minutes(10)));
      auto packed = psio::to_pssz(rows[0]);
      CHECK((std::search(packed.begin(), packed.end(), value->begin(), value->end()) ==
             packed.end()));
   }

   CHECK(f.infoOf(begun.ticket).state == "used");
   CHECK(f.countOfAll() == 1);
   CHECK(f.madeFor(begun.ticket) == 1);
   for (int again = 0; again < 2; ++again)
      CHECK(HostFixture::goesBack(f.ready(begun.ticket), "used"));
   CHECK(f.handoffs().size() == 1);
   CHECK(f.countOfAll() == 1);
   CHECK(f.madeFor(begun.ticket) == 1);

   auto waiting = f.begun("dev");
   CHECK(HostFixture::goesBack(f.ready(begun.ticket, false), "other-browser"));
   CHECK(HostFixture::goesBack(f.ready(waiting.ticket, false), "other-browser"));
   CHECK(f.handoffs().size() == 1);

   f.configure(HostSettings{}.members() + R"(,"providers":[{"name":"x","client_id":"cid"}])");
   f.t.setVaultSecret("x-signup.x", "sec");
   {
      auto started = f.begun("x");
      CHECK(HostFixture::goesBack(f.ready(started.ticket), "unknown"));
      CHECK(f.handoffs().size() == 1);
   }

   f.configure(HostSettings{.open = false}.members());
   CHECK(HostFixture::goesBack(f.ready(waiting.ticket), "closed"));
   CHECK(HostFixture::goesBack(f.ready(begun.ticket), "used"));
   f.configure(HostSettings{}.members());
   f.t.lockVault();
   CHECK(HostFixture::goesBack(f.ready(waiting.ticket), "closed"));
   f.t.unlockVault();
   CHECK(f.handoffs().size() == 1);
   CHECK(f.infoOf(waiting.ticket).state == "verified");

   f.expireTicket(waiting.ticket);
   CHECK(HostFixture::goesBack(f.ready(waiting.ticket), "timeout"));
   CHECK(f.cookieOf(waiting.ticket).empty());
   f.expireTicket(begun.ticket);
   CHECK(HostFixture::goesBack(f.ready(begun.ticket), "used"));
   CHECK(f.handoffs().size() == 1);
   CHECK(f.countOfAll() == 1);

   {
      auto unknown = f.ready(std::string(43, 'A'));
      CHECK(unknown.status == HttpStatus::seeOther);
      CHECK(headerOf(unknown, "location") == "/");
      CHECK(f.handoffs().size() == 1);
   }
}

TEST_CASE("x-signup: one provider identity is handed off as often as the host's limit allows in "
          "its window, and no more")
{
   HostFixture f{HostSettings{.perIdentity = std::pair{2u, 3600u}}};
   auto        mine = f.begun("dev");
   (void)f.handedOff(mine.ticket);
   (void)f.handedOff(f.begunAs(mine.ticket).ticket);
   auto third = f.begunAs(mine.ticket);
   CHECK(HostFixture::goesBack(f.ready(third.ticket), "limit-identity"));
   CHECK(f.handoffs().size() == 2);
   CHECK(f.countOfAll() == 2);
   CHECK(f.madeFor(mine.ticket) == 2);
   CHECK(f.infoOf(third.ticket).state == "verified");

   auto other = f.begun("dev");
   (void)f.handedOff(other.ticket);
   CHECK(HostFixture::goesBack(f.ready(third.ticket), "limit-identity"));
   CHECK(f.countOfAll() == 3);

   f.ageIdentityWindow(mine.ticket, std::chrono::seconds(1800));
   CHECK(HostFixture::goesBack(f.ready(third.ticket), "limit-identity"));
   f.ageIdentityWindow(mine.ticket, std::chrono::seconds(1801));
   (void)f.handedOff(third.ticket);
   CHECK(f.handoffs().size() == 4);
   CHECK(f.countOfAll() == 4);
   CHECK(f.madeFor(mine.ticket) == 1);
}

TEST_CASE("x-signup: a host hands off as many as its limit on all allows in its window, whoever "
          "asks, and is closed for now once it is reached")
{
   HostFixture       f{HostSettings{.inAll = std::pair{2u, 3600u}}};
   auto              opening = [&] { return f.t.http(XSignup::service).get<Opening>("/status"); };
   const std::string full =
       "Sign-up by invitation is closed for now: this host has given all the invitations its "
       "limit allows. Come back later.";
   auto closedForNow = [&]
   {
      auto told = opening();
      CHECK(!told.open);
      CHECK(told.why == full);
      auto tickets = f.ticketRows();
      auto begun   = f.begin("dev");
      CHECK(begun.status == HttpStatus::serviceUnavailable);
      CHECK(errorOf(begun) == full);
      CHECK(cookiesOf(begun).empty());
      CHECK(f.ticketRows() == tickets);
   };

   auto first  = f.begun("dev");
   auto second = f.begun("dev");
   auto third  = f.begun("dev");
   auto held   = f.handedOff(first.ticket);
   CHECK(opening().open);
   (void)f.handedOff(second.ticket);
   CHECK(HostFixture::goesBack(f.ready(third.ticket), "limit-all"));
   CHECK(f.handoffs().size() == 2);
   CHECK(f.countOfAll() == 2);
   closedForNow();
   CHECK(f.t.http(XSignup::service).get<IssuerInfo>("/issuer").ready);
   CHECK(HostFixture::invitationOf(f.ask(held, temporaryKey())).has_value());

   f.ageWindowOfAll(std::chrono::seconds(1800));
   closedForNow();
   CHECK(HostFixture::goesBack(f.ready(third.ticket), "limit-all"));
   f.ageWindowOfAll(std::chrono::seconds(1801));
   {
      auto told = opening();
      CHECK(told.open);
      CHECK(told.why.empty());
   }
   (void)f.handedOff(third.ticket);
   CHECK(f.handoffs().size() == 3);
   CHECK(f.countOfAll() == 1);
   CHECK(f.begin("dev").status == HttpStatus::ok);
}

TEST_CASE("x-signup: /status names the invite service the host is set to use, and null while it "
          "names none")
{
   Fixture f;
   auto    named = [&](const std::string& target = "/status")
   {
      auto reply = f.t.http(XSignup::service).get<HttpReply>(target);
      REQUIRE(reply.status == HttpStatus::ok);
      auto        said  = psio::from_ijson<psio::json_value>(textOf(reply));
      const auto* value = said.find("invite_service");
      REQUIRE(value != nullptr);
      if (value->is_null())
         return std::string{"null"};
      REQUIRE(value->as_string() != nullptr);
      return "\"" + *value->as_string() + "\"";
   };
   f.configure(R"("open":true,"dev_provider":true)");
   CHECK(named() == "null");
   CHECK(named("/status?invite_service=elsewhere") == "null");

   f.configure(HostSettings{.service = "elsewhere"}.members());
   CHECK(!f.status().open);
   CHECK(named() == "\"elsewhere\"");
   CHECK(named("/status?invite_service=invite") == "\"elsewhere\"");

   f.configure(HostSettings{.open = false}.members());
   CHECK(named() == "\"invite\"");

   f.configure(HostSettings{}.members());
   CHECK(f.status().open);
   CHECK(named() == "\"invite\"");

   f.configure(R"("open":true,"dev_provider":true)");
   CHECK(named() == "null");
}

TEST_CASE("x-signup: /invite signs one invitation for one hand-off, for the invite service's "
          "page only")
{
   HostFixture f;
   f.nextBlock();
   const auto asker  = f.t.addAccount("hostasker");
   auto       issuer = f.t.http(XSignup::service).get<IssuerInfo>("/issuer");
   REQUIRE(issuer.key.size() == 65);
   const std::vector<std::uint8_t> issuerPoint(issuer.key.begin(), issuer.key.end());

   auto begun   = f.begun("dev");
   auto handoff = f.handedOff(begun.ticket);
   auto key     = temporaryKey();

   for (const std::string origin :
        {"", ownOrigin.c_str(), "https://home.psibase.io", "https://supervisor.psibase.io",
         "https://psibase.io", "http://invite.psibase.io", "https://invite.psibase.io:8080",
         "https://invite.psibase.io.evil.example", "https://campaign1.psibase.io"})
   {
      INFO(origin);
      auto reply = f.ask(handoff, key, origin);
      CHECK(reply.status == HttpStatus::forbidden);
      CHECK(textOf(reply) == "Only the invite service's own page asks this.");
      CHECK(headerOf(reply, "access-control-allow-origin").empty());
      if (!origin.empty())
      {
         CHECK(f.preflight(origin).status == HttpStatus::forbidden);
      }
   }
   CHECK(f.spentHandoffs() == 0);
   {
      auto allowed = f.preflight(inviteOrigin);
      CHECK(allowed.status == HttpStatus::ok);
      CHECK(headerOf(allowed, "access-control-allow-origin") == inviteOrigin);
      CHECK(headerOf(allowed, "access-control-allow-methods") == "POST");
      CHECK(headerOf(allowed, "access-control-allow-headers") == "content-type");
   }

   for (const auto& body :
        {std::vector<char>{}, std::vector<char>(3, '\xff'),
         std::vector<char>{'{', '"', 't', 'i', 'c', 'k', 'e', 't', '"', ':', '"', 'x', '"', '}'}})
   {
      INFO(body.size());
      auto reply = f.askRaw(body);
      CHECK(reply.status == HttpStatus::badRequest);
      CHECK(textOf(reply) == "That is not a request for an invitation.");
   }
   for (const std::size_t size : {0u, 31u, 33u, 64u})
   {
      INFO(size);
      auto reply = f.ask(std::string(size, 'z'), key);
      CHECK(reply.status == HttpStatus::badRequest);
      CHECK(textOf(reply) == "That is not a request for an invitation.");
   }
   {
      auto compressed = key;
      compressed[0]   = 0x02;
      CHECK(f.ask(handoff, compressed).status == HttpStatus::badRequest);
      CHECK(f.askRaw(std::vector<char>(2000, '\0')).status == HttpStatus::contentTooLarge);
      for (const std::string method : {"GET", "PUT", "DELETE"})
      {
         INFO(method);
         HttpRequestBuilder builder{XSignup::service};
         builder.header("Origin", inviteOrigin);
         CHECK(f.t.http(builder.request(method, "/invite")).status ==
               HttpStatus::methodNotAllowed);
      }
   }
   CHECK(f.spentHandoffs() == 0);
   CHECK(f.stubCalls() == 0);

   auto reply = f.ask(handoff, key);
   CHECK(headerOf(reply, "access-control-allow-origin") == inviteOrigin);
   CHECK(headerOf(reply, "cache-control") == "no-store");
   auto made = HostFixture::invitationOf(reply);
   REQUIRE(made.has_value());
   CHECK(made->refused == 0);
   auto sent = HostFixture::sentTo(*made);
   REQUIRE(sent.has_value());
   CHECK(sent->child == AccountNumber{"campaign1"});
   CHECK((sent->issuerKey == issuerPoint));
   CHECK((sent->temporaryKey == std::vector<std::uint8_t>(key.begin(), key.end())));
   REQUIRE(made->signature.size() == 64);
   CHECK(f.verifies(asker, stubDigest(made->statement), issuerPoint, made->signature));
   CHECK(!f.verifies(asker, sha256(made->statement.data(), made->statement.size()), issuerPoint,
                     made->signature));
   CHECK(f.spentHandoffs() == 1);
   CHECK(f.stubCalls() == 1);

   for (const auto& again : {key, temporaryKey(0x33)})
   {
      auto second = f.ask(handoff, again);
      CHECK(second.status == HttpStatus::conflict);
      CHECK(second.contentType == "text/plain");
      CHECK(textOf(second) == "This sign-up was used for an invitation already. Start again.");
      CHECK(headerOf(second, "access-control-allow-origin") == inviteOrigin);
   }
   CHECK(f.stubCalls() == 1);

   {
      auto unknown = f.ask(std::string(32, 'z'), key);
      CHECK(unknown.status == HttpStatus::notFound);
      CHECK(textOf(unknown) == "This sign-up is not known here. Start again.");
   }

   {
      auto late = f.newHandoff();
      f.expireHandoff(late);
      auto expired = f.ask(late, key);
      CHECK(expired.status == HttpStatus::gone);
      CHECK(textOf(expired) == "This sign-up has expired. Start again.");
      CHECK(f.ask(late, key).status == HttpStatus::notFound);
      CHECK(f.handoffs().size() == 1);
   }
}

TEST_CASE("x-signup: what the invite service is sent is the host's own, and what it refuses is "
          "told as its own code, with nothing signed")
{
   HostFixture f;
   f.nextBlock();
   const auto asker  = f.t.addAccount("hostasker");
   auto       issuer = f.t.http(XSignup::service).get<IssuerInfo>("/issuer");
   REQUIRE(issuer.key.size() == 65);
   const std::vector<std::uint8_t> issuerPoint(issuer.key.begin(), issuer.key.end());
   using TestService::InviteStub;
   const std::string notAnInvitation =
       "The invite service's answer was not an invitation this host can sign. Start again.";

   std::uint32_t asked    = 0;
   std::size_t   spent    = 0;
   auto          onceMore = [&](const std::string& handoff)
   {
      ++asked;
      ++spent;
      CHECK(f.stubCalls() == asked);
      CHECK(f.spentHandoffs() == spent);
      CHECK(f.ask(handoff, temporaryKey()).status == HttpStatus::conflict);
      CHECK(f.stubCalls() == asked);
   };

   {
      auto handoff = f.newHandoff();
      auto failed  = f.ask(handoff, temporaryKey(InviteStub::aborts));
      CHECK(failed.status == HttpStatus::internalServerError);
      onceMore(handoff);
   }

   for (const auto marker : {InviteStub::refuses, InviteStub::refusesFilled})
   {
      INFO(static_cast<int>(marker));
      auto handoff = f.newHandoff();
      auto reply   = f.ask(handoff, temporaryKey(marker));
      CHECK(reply.status == HttpStatus::ok);
      CHECK(headerOf(reply, "access-control-allow-origin") == inviteOrigin);
      CHECK(headerOf(reply, "cache-control") == "no-store");
      auto told = HostFixture::invitationOf(reply);
      REQUIRE(told.has_value());
      CHECK(told->refused == InviteStub::refusedAs);
      CHECK(told->statement.empty());
      CHECK(told->signature.empty());
      onceMore(handoff);
   }

   for (const auto marker : {InviteStub::tooLong, InviteStub::isEmpty})
   {
      INFO(static_cast<int>(marker));
      auto handoff = f.newHandoff();
      auto refused = f.ask(handoff, temporaryKey(marker));
      CHECK(refused.status == HttpStatus::badGateway);
      CHECK(textOf(refused) == notAnInvitation);
      CHECK(headerOf(refused, "access-control-allow-origin") == inviteOrigin);
      onceMore(handoff);
   }

   {
      auto handoff = f.newHandoff();
      auto key     = temporaryKey(InviteStub::isLong);
      auto made    = HostFixture::invitationOf(f.ask(handoff, key));
      REQUIRE(made.has_value());
      CHECK(made->refused == 0);
      CHECK(made->statement.size() > InviteStub::longBy);
      auto sent = HostFixture::sentTo(*made);
      REQUIRE(sent.has_value());
      CHECK(sent->filler.size() == InviteStub::longBy);
      CHECK((sent->issuerKey == issuerPoint));
      CHECK((sent->temporaryKey == std::vector<std::uint8_t>(key.begin(), key.end())));
      REQUIRE(made->signature.size() == 64);
      CHECK(f.verifies(asker, stubDigest(made->statement), issuerPoint, made->signature));
      onceMore(handoff);
   }

   f.configure(HostSettings{.campaign = "campaign2"}.members());
   {
      auto made = HostFixture::invitationOf(f.ask(f.newHandoff(), temporaryKey(0x44)));
      REQUIRE(made.has_value());
      auto sent = HostFixture::sentTo(*made);
      REQUIRE(sent.has_value());
      CHECK(sent->child == AccountNumber{"campaign2"});
      CHECK((sent->issuerKey == issuerPoint));
   }
}

TEST_CASE("x-signup: the hand-off address and the page that may ask are the setting's, and an "
          "answer that is no record is not signed")
{
   HostFixture f;
   f.nextBlock();
   f.t.addService(TestService::InviteStubRaw::service, "InviteStubRaw.wasm");
   f.nextBlock();
   const std::string raw       = TestService::InviteStubRaw::service.str();
   const std::string rawOrigin = "https://" + raw + ".psibase.io";
   const std::string rawAt     = "https://home.psibase.io/@" + raw + "/i/new#host=";
   f.configure(HostSettings{.service = raw}.members());

   auto reply = f.ready(f.begun("dev").ticket);
   CHECK(!HostFixture::handoffOf(reply).has_value());
   auto value = HostFixture::handoffOf(reply, rawAt);
   REQUIRE(value.has_value());
   REQUIRE(value->size() == 32);

   auto key = temporaryKey();
   CHECK(f.ask(*value, key, inviteOrigin).status == HttpStatus::forbidden);
   CHECK(f.preflight(inviteOrigin).status == HttpStatus::forbidden);
   CHECK(headerOf(f.preflight(rawOrigin), "access-control-allow-origin") == rawOrigin);
   CHECK(f.spentHandoffs() == 0);

   auto refused = f.ask(*value, key, rawOrigin);
   CHECK(refused.status == HttpStatus::badGateway);
   CHECK(textOf(refused) ==
         "The invite service's answer was not an invitation this host can sign. Start again.");
   CHECK(headerOf(refused, "access-control-allow-origin") == rawOrigin);
   CHECK(f.spentHandoffs() == 1);
   CHECK(f.stubCalls() == 0);
   CHECK(f.ask(*value, key, rawOrigin).status == HttpStatus::conflict);
}

TEST_CASE("x-signup: /invite signs nothing while the host is closed, and a closed host spends "
          "no hand-off")
{
   HostFixture   f;
   auto          handoff = f.newHandoff();
   auto          waiting = f.begun("dev");
   auto          key     = temporaryKey();
   std::uint32_t asked   = 0;
   auto          closed  = [&](const std::string& sentence)
   {
      INFO(sentence);
      auto reply = f.ask(handoff, key);
      CHECK(reply.status == HttpStatus::serviceUnavailable);
      CHECK(reply.contentType == "text/plain");
      CHECK(textOf(reply) == sentence);
      CHECK(f.stubCalls() == asked);
   };

   f.configure(HostSettings{.open = false}.members());
   closed("This network isn't inviting new accounts right now.");
   f.configure(HostSettings{.perIdentity = std::nullopt}.members());
   closed("Sign-up by invitation is closed: this host's limits on invitations are not set.");
   f.configure(HostSettings{}.members());
   f.t.lockVault();
   closed(lockedWords);
   f.t.unlockVault();
   CHECK(f.spentHandoffs() == 0);
   REQUIRE(f.handoffs().size() == 1);

   CHECK(HostFixture::invitationOf(f.ask(handoff, key)).has_value());
   CHECK(f.spentHandoffs() == 1);
   asked = 1;
   CHECK(f.stubCalls() == asked);

   f.configure(HostSettings{.campaign = std::nullopt}.members());
   closed("Sign-up by invitation is closed: this host has no campaign set to issue invitations "
          "for.");
   CHECK(HostFixture::goesBack(f.ready(waiting.ticket), "closed"));

   f.configure(R"("open":true,"dev_provider":true)");
   {
      auto reply = f.ask(handoff, key);
      CHECK(reply.status == HttpStatus::serviceUnavailable);
      CHECK(textOf(reply) ==
            "Sign-up by invitation is closed: this host has no invite service set.");
      CHECK(headerOf(reply, "access-control-allow-origin").empty());
      CHECK(HostFixture::goesBack(f.ready(waiting.ticket), "closed"));
   }
   CHECK(f.stubCalls() == asked);
   CHECK(f.infoOf(waiting.ticket).state == "verified");
}

TEST_CASE("x-signup: a hand-off past its time is removed, spent or not, where one is next made "
          "or redeemed and where the settings are put, and one that was used says so first")
{
   HostFixture       f;
   auto              key = temporaryKey();
   const std::string usedWords = "This sign-up was used for an invitation already. Start again.";

   auto spent = f.newHandoff();
   REQUIRE(HostFixture::invitationOf(f.ask(spent, key)).has_value());
   auto unspent = f.newHandoff();
   auto live    = f.newHandoff();
   REQUIRE(f.handoffs().size() == 3);
   f.expireHandoff(spent);
   f.expireHandoff(unspent);
   {
      auto again = f.ask(spent, key);
      CHECK(again.status == HttpStatus::conflict);
      CHECK(textOf(again) == usedWords);
   }
   CHECK(f.handoffs().size() == 1);
   CHECK(f.ask(spent, key).status == HttpStatus::notFound);
   CHECK(f.ask(unspent, key).status == HttpStatus::notFound);
   CHECK(f.stubCalls() == 1);

   auto second = f.newHandoff();
   REQUIRE(HostFixture::invitationOf(f.ask(second, key)).has_value());
   f.expireHandoff(second);
   REQUIRE(f.handoffs().size() == 2);
   f.configure(HostSettings{.open = false}.members());
   CHECK(f.handoffs().size() == 1);

   f.configure(HostSettings{}.members());
   auto third = f.newHandoff();
   f.expireHandoff(third);
   REQUIRE(f.handoffs().size() == 2);
   (void)f.newHandoff();
   CHECK(f.handoffs().size() == 2);
   CHECK(f.ask(third, key).status == HttpStatus::notFound);

   CHECK(HostFixture::invitationOf(f.ask(live, key)).has_value());
}

TEST_CASE("x-signup: a hand-off made for another invite service or campaign is removed with the "
          "change of the setting, and is not redeemed")
{
   HostFixture       f;
   auto              key          = temporaryKey();
   const std::string unknownWords = "This sign-up is not known here. Start again.";
   auto              gone         = [&](const std::string& handoff)
   {
      auto reply = f.ask(handoff, key);
      CHECK(reply.status == HttpStatus::notFound);
      CHECK(textOf(reply) == unknownWords);
   };

   auto kept = f.newHandoff();
   f.configure(HostSettings{.open = false}.members());
   f.configure(
       HostSettings{.perIdentity = std::pair{5u, 60u}, .inAll = std::pair{50u, 60u}}.members());
   CHECK(f.handoffs().size() == 1);

   f.configure(HostSettings{.campaign = "campaign2"}.members());
   CHECK(f.handoffs().empty());
   gone(kept);

   auto second = f.newHandoff();
   f.configure(HostSettings{.service = "elsewhere", .campaign = "campaign2"}.members());
   CHECK(f.handoffs().empty());
   f.configure(HostSettings{.campaign = "campaign2"}.members());
   gone(second);

   auto third = f.newHandoff();
   f.configure(HostSettings{.campaign = std::nullopt}.members());
   CHECK(f.handoffs().empty());
   f.configure(HostSettings{}.members());
   gone(third);
   CHECK(f.stubCalls() == 0);

   auto made = HostFixture::invitationOf(f.ask(f.newHandoff(), key));
   REQUIRE(made.has_value());
   auto sent = HostFixture::sentTo(*made);
   REQUIRE(sent.has_value());
   CHECK(sent->child == AccountNumber{"campaign1"});
   CHECK(f.stubCalls() == 1);
}
