// x-admin: the direct admin's passkey (gofractally/psibase#2395). A
// one-time password enrols it, a sign-in with it gives a cookie session,
// and the session is an admin's authority under the same-origin rule.
//
// The passkey is a P-256 key held by the test; authenticatorData and
// clientDataJSON are written by hand, as a browser and an authenticator
// would write them.
#include <services/local/XAdmin.hpp>

#include <catch2/catch_test_macros.hpp>
#include <psibase/Actor.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/base64.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/tester.hpp>
#include <psibase/testerApi.hpp>
#include <services/local/XHttp.hpp>
#include <services/system/PrivateKeyInfo.hpp>
#include <services/system/Spki.hpp>

#include <algorithm>
#include <array>
#include <chrono>
#include <format>
#include <memory>
#include <optional>
#include <span>
#include <vector>

using namespace psibase;
using namespace LocalService;
using SystemService::AuthSig::PrivateKeyInfo;
using SystemService::AuthSig::SubjectPublicKeyInfo;

namespace
{
   const std::string adminHost = "x-admin.psibase.io";
   const std::string ownOrigin = "https://x-admin.psibase.io";
   const std::string password  = "correct horse battery";
   // Not loopback: a request that carries it is not an admin by the
   // socket rule, so a cookie is its only authority.
   const HttpHeader remote{"X-Forwarded-For", "203.0.113.9"};

   struct State
   {
      bool        enrolled;
      bool        armed;
      bool        signedIn;
      bool        authorized;
      std::string rpId;
      std::string rootHost;
      PSIO_REFLECT(State, enrolled, armed, signedIn, authorized, rpId, rootHost)
   };
   struct Challenge
   {
      std::string challenge;
      std::string rpId;
      PSIO_REFLECT(Challenge, challenge, rpId)
   };
   struct SignInChallenge
   {
      std::string              challenge;
      std::string              rpId;
      std::vector<std::string> credentialIds;
      std::uint32_t            timeout;
      PSIO_REFLECT(SignInChallenge, challenge, rpId, credentialIds, timeout)
   };
   struct CredentialParam
   {
      std::string  type;
      std::int32_t alg;
      PSIO_REFLECT(CredentialParam, type, alg)
   };
   struct User
   {
      std::string id;
      std::string name;
      PSIO_REFLECT(User, id, name)
   };
   struct EnrollChallenge
   {
      std::string                  challenge;
      std::string                  rpId;
      std::string                  rpName;
      User                         user;
      std::vector<CredentialParam> pubKeyCredParams;
      std::uint32_t                timeout;
      PSIO_REFLECT(EnrollChallenge, challenge, rpId, rpName, user, pubKeyCredParams, timeout)
   };

   std::string text(const HttpReply& reply)
   {
      return std::string(reply.body.begin(), reply.body.end());
   }

   template <typename T>
   T as(const HttpReply& reply)
   {
      INFO(text(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      return psio::from_ijson<T>(text(reply));
   }

   std::string b64(std::string_view bytes)
   {
      return toBase64Url(bytes);
   }

   std::string b64(const std::vector<unsigned char>& bytes)
   {
      return toBase64Url(std::string_view{reinterpret_cast<const char*>(bytes.data()), bytes.size()});
   }

   // The order of P-256, big-endian
   constexpr std::array<unsigned char, 32> order = {
       0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
       0xbc, 0xe6, 0xfa, 0xad, 0xa7, 0x17, 0x9e, 0x84, 0xf3, 0xb9, 0xca, 0xc2, 0xfc, 0x63, 0x25, 0x51};

   // DER INTEGER of a 32-byte big-endian number
   void derInteger(std::string& out, std::span<const unsigned char> number)
   {
      while (number.size() > 1 && number[0] == 0)
         number = number.subspan(1);
      bool pad = number[0] & 0x80;
      out += '\x02';
      out += static_cast<char>(number.size() + pad);
      if (pad)
         out += '\0';
      out.append(reinterpret_cast<const char*>(number.data()), number.size());
   }

   // r || s as a DER ECDSA-Sig-Value
   std::string derSignature(std::span<const unsigned char> rs)
   {
      std::string body;
      derInteger(body, rs.subspan(0, 32));
      derInteger(body, rs.subspan(32, 32));
      std::string out = "\x30";
      out += static_cast<char>(body.size());
      return out + body;
   }

   struct Passkey
   {
      PrivateKeyInfo       priv = PrivateKeyInfo::create("secp256r1");
      SubjectPublicKeyInfo pub  = getSubjectPublicKeyInfo(priv);
      std::string          id   = "credential-one";

      // r || s over authenticatorData || SHA-256(clientDataJSON), low-S
      std::vector<unsigned char> rawSign(std::string_view authData, std::string_view clientData) const
      {
         auto        clientHash = sha256(clientData.data(), clientData.size());
         std::string message{authData};
         message.append(reinterpret_cast<const char*>(clientHash.data()), clientHash.size());
         return SystemService::AuthSig::sign(priv, sha256(message.data(), message.size()));
      }
      std::string sign(std::string_view authData, std::string_view clientData) const
      {
         return derSignature(rawSign(authData, clientData));
      }
      // The same signature with s replaced by n - s: as valid, and what
      // an authenticator is free to produce.
      std::string signHighS(std::string_view authData, std::string_view clientData) const
      {
         auto rs     = rawSign(authData, clientData);
         int  borrow = 0;
         for (int i = 31; i >= 0; --i)
         {
            int d      = order[i] - rs[32 + i] - borrow;
            borrow     = d < 0;
            rs[32 + i] = static_cast<unsigned char>(d + (borrow ? 256 : 0));
         }
         return derSignature(rs);
      }
   };

   std::string authData(std::string_view rpId, unsigned char flags)
   {
      auto        hash = sha256(rpId.data(), rpId.size());
      std::string out(reinterpret_cast<const char*>(hash.data()), hash.size());
      out += static_cast<char>(flags);
      out.append(4, '\0');  // signature counter
      return out;
   }

   std::string clientData(std::string_view type, std::string_view challenge, std::string_view origin)
   {
      return std::format(R"({{"type":"{}","challenge":"{}","origin":"{}","crossOrigin":false}})",
                         type, challenge, origin);
   }

   struct IssuedToken
   {
      std::string   token;
      std::uint32_t expires;
      PSIO_REFLECT(IssuedToken, token, expires)
   };
   struct ChainLogin
   {
      std::string                  access_token;
      std::string                  token_type;
      std::optional<std::uint32_t> expires;
      PSIO_REFLECT(ChainLogin, access_token, token_type, expires)
   };

   std::uint32_t nowSeconds()
   {
      return static_cast<std::uint32_t>(std::chrono::duration_cast<std::chrono::seconds>(
                                            std::chrono::system_clock::now().time_since_epoch())
                                            .count());
   }

   struct Fixture
   {
      std::unique_ptr<TestChain> owned;
      TestChain&                 t;
      Passkey                    passkey;

      Fixture() : owned(new TestChain), t(*owned) {}
      explicit Fixture(TestChain& chain) : t(chain) {}

      // The environment alone, as it would have been when the node started
      void setPassword(const std::string& enrollPassword)
      {
         setEnv("PSIBASE_ADMIN_ENROLL_PASSWORD", enrollPassword);
      }
      void setEnv(const std::string& name, const std::string& value)
      {
         EnvRow env{name, value};
         tester::raw::checkoutSubjective(t.nativeHandle());
         t.kvPut(env.db, env.key(), env);
         check(tester::raw::commitSubjective(t.nativeHandle()), "Failed to commit changes");
      }

      // A token for the other local services, asked for by the admin page
      HttpReply askToken(std::vector<HttpHeader> headers = {})
      {
         return post("/admin-login/token", "", std::move(headers));
      }
      std::string token(std::vector<HttpHeader> headers = {})
      {
         return as<IssuedToken>(askToken(std::move(headers))).token;
      }

      // A request from elsewhere to another local service, with a token
      // and an Origin (either may be empty: none)
      HttpStatus use(const std::string& service,
                     const std::string& target,
                     const std::string& tok,
                     const std::string& origin = ownOrigin,
                     const std::string& method = "GET")
      {
         std::vector<HttpHeader> headers{remote};
         if (!tok.empty())
            headers.push_back({"Authorization", "Bearer padm." + tok});
         if (!origin.empty())
            headers.push_back({"Origin", origin});
         return send(method, target, "", std::move(headers), service + ".psibase.io").status;
      }
      // x-peers answers /peers to an admin; x-packages has nothing at
      // /nothing, which an admin is told and anyone else is not
      bool peers(const std::string& tok, const std::string& origin = ownOrigin)
      {
         auto status = use("x-peers", "/peers", tok, origin);
         CHECK((status == HttpStatus::ok || status == HttpStatus::unauthorized));
         return status == HttpStatus::ok;
      }
      bool packages(const std::string& tok, const std::string& origin = ownOrigin)
      {
         auto status = use("x-packages", "/nothing", tok, origin);
         CHECK((status == HttpStatus::notFound || status == HttpStatus::unauthorized));
         return status == HttpStatus::notFound;
      }

      // A start of a node with these listeners (the JSON of the host
      // option `listen`): what stops it, if anything does
      std::optional<std::string> startListening(const std::string& enrollPassword,
                                                const std::string& listen,
                                                bool               reset = false)
      {
         HostConfigRow config{
             "psitest", std::format(R"({{"host":{{"hosts":["psibase.io"],"listen":{}}}{}}})", listen,
                                    reset ? R"(,"service":{"argv":["--admin-reset-passkey"]})" : "")};
         EnvRow env{"PSIBASE_ADMIN_ENROLL_PASSWORD", enrollPassword};
         tester::raw::checkoutSubjective(t.nativeHandle());
         t.kvPut(config.db, config.key(), config);
         t.kvPut(env.db, env.key(), env);
         check(tester::raw::commitSubjective(t.nativeHandle()), "Failed to commit changes");
         transactor<XHttp> xhttp{AccountNumber{}, XHttp::service};
         return tester::runAction(t.nativeHandle(), RunMode::rpc, true, xhttp.startSession()).error;
      }

      // What a start of the node does, with this environment and command line
      void start(const std::string& enrollPassword, bool reset = false)
      {
         HostConfigRow config{
             "psitest",
             reset ? R"({"host":{"hosts":["psibase.io"]},"service":{"argv":["--admin-reset-passkey"]}})"
                   : R"({"host":{"hosts":["psibase.io"]}})"};
         EnvRow env{"PSIBASE_ADMIN_ENROLL_PASSWORD", enrollPassword};
         tester::raw::checkoutSubjective(t.nativeHandle());
         t.kvPut(config.db, config.key(), config);
         t.kvPut(env.db, env.key(), env);
         check(tester::raw::commitSubjective(t.nativeHandle()), "Failed to commit changes");
         transactor<XHttp> xhttp{AccountNumber{}, XHttp::service};
         expect(tester::runAction(t.nativeHandle(), RunMode::rpc, true, xhttp.startSession()));
      }

      HttpReply send(std::string             method,
                     std::string             target,
                     std::string             body    = "",
                     std::vector<HttpHeader> headers = {},
                     std::string             host    = adminHost)
      {
         return t.http(HttpRequest{.host        = std::move(host),
                                   .method      = std::move(method),
                                   .target      = std::move(target),
                                   .contentType = body.empty() ? "" : "application/json",
                                   .headers     = std::move(headers),
                                   .body        = std::vector<char>(body.begin(), body.end())});
      }

      // A POST from the admin host's own page
      HttpReply post(std::string target, std::string body, std::vector<HttpHeader> headers = {})
      {
         headers.push_back({"Origin", ownOrigin});
         return send("POST", std::move(target), std::move(body), std::move(headers));
      }

      State state(std::vector<HttpHeader> headers = {})
      {
         return as<State>(send("GET", "/admin-login/state", "", std::move(headers)));
      }

      HttpReply enrollBegin(const std::string& pw = password)
      {
         return post("/admin-login/enroll/begin", std::format(R"({{"password":"{}"}})", pw));
      }

      std::string enrollChallenge() { return as<Challenge>(enrollBegin()).challenge; }

      HttpReply enrollFinish(const std::string& challenge,
                             const std::string& client,
                             const std::string& auth,
                             const std::string& publicKey,
                             int                algorithm = -7)
      {
         return post("/admin-login/enroll/finish",
                     std::format(R"({{"challenge":"{}","credentialId":"{}","clientDataJSON":"{}",)"
                                 R"("authenticatorData":"{}","publicKey":"{}","algorithm":{}}})",
                                 challenge, b64(passkey.id), b64(client), b64(auth), publicKey,
                                 algorithm));
      }

      // Enrols the fixture's passkey; returns the reply
      HttpReply enroll()
      {
         auto challenge = enrollChallenge();
         return enrollFinish(challenge, clientData("webauthn.create", challenge, ownOrigin),
                             authData(adminHost, 0x45), b64(passkey.pub.data));
      }

      std::string signInChallenge()
      {
         return as<Challenge>(post("/admin-login/begin", "{}")).challenge;
      }

      HttpReply signInFinish(const std::string& challenge,
                             const std::string& client,
                             const std::string& auth,
                             const std::string& signature,
                             const std::string& credentialId = "credential-one")
      {
         return post("/admin-login/finish",
                     std::format(R"({{"challenge":"{}","credentialId":"{}","clientDataJSON":"{}",)"
                                 R"("authenticatorData":"{}","signature":"{}"}})",
                                 challenge, b64(credentialId), b64(client), b64(auth),
                                 b64(signature)));
      }

      HttpReply signIn()
      {
         auto challenge = signInChallenge();
         auto client    = clientData("webauthn.get", challenge, ownOrigin);
         auto auth      = authData(adminHost, 0x05);
         return signInFinish(challenge, client, auth, passkey.sign(auth, client));
      }
   };

   // The value of the session cookie a reply sets
   std::string cookieOf(const HttpReply& reply)
   {
      for (const auto& header : reply.headers)
      {
         if (header.matches("set-cookie") && header.value.starts_with("__Host-ADMIN="))
         {
            std::string_view value{header.value};
            value.remove_prefix(13);
            auto attributes = value.substr(std::min(value.size(), value.find(';')));
            CHECK(attributes.find("; HttpOnly") != std::string_view::npos);
            CHECK(attributes.find("; Secure") != std::string_view::npos);
            CHECK(attributes.find("; SameSite=Strict") != std::string_view::npos);
            CHECK(attributes.find("; Path=/") != std::string_view::npos);
            return std::string{value.substr(0, value.find(';'))};
         }
      }
      return {};
   }

   HttpHeader cookie(const std::string& value)
   {
      return {"Cookie", "__Host-ADMIN=" + value};
   }

   bool hasHeader(const HttpReply& reply, std::string_view name)
   {
      return std::ranges::any_of(reply.headers, [&](const auto& h) { return h.matches(name); });
   }

   std::size_t challengeCount()
   {
      std::size_t n = 0;
      for (auto row : XAdmin{}.open<AdminChallengeTable>().getIndex<0>())
         ++n;
      return n;
   }
}  // namespace

TEST_CASE("x-admin login: state, arming and the wrong-try limit, with no chain")
{
   Fixture f;

   // No password: nobody can enrol. Over the tester's local connection
   // every request is an admin already, without being signed in.
   {
      auto reply = f.send("GET", "/admin-login/state");
      CHECK(hasHeader(reply, "cache-control"));
      CHECK(!hasHeader(reply, "access-control-allow-origin"));
      auto state = as<State>(reply);
      CHECK(!state.enrolled);
      CHECK(!state.armed);
      CHECK(!state.signedIn);
      CHECK(state.authorized);
      CHECK(state.rpId == adminHost);
      CHECK(state.rootHost == "psibase.io");
   }
   // A visitor from elsewhere has no authority, and may still ask
   CHECK(!f.state({remote}).authorized);
   CHECK(f.send("GET", "/config", "", {remote}).status == HttpStatus::unauthorized);
   CHECK(f.send("GET", "/config").status == HttpStatus::ok);
   CHECK(f.enrollBegin().status == HttpStatus::conflict);
   CHECK(f.post("/admin-login/begin", "{}").status == HttpStatus::conflict);

   // Too short
   f.start("fifteen chars..");
   CHECK(!f.state().armed);
   CHECK(f.enrollBegin("fifteen chars..").status == HttpStatus::conflict);

   f.start(password);
   CHECK(f.state().armed);
   CHECK(f.state({remote}).armed);

   // Only the admin host's own pages
   auto body = std::format(R"({{"password":"{}"}})", password);
   CHECK(f.send("POST", "/admin-login/enroll/begin", body).status == HttpStatus::forbidden);
   CHECK(f.send("POST", "/admin-login/enroll/begin", body, {{"Origin", "https://psibase.io"}})
             .status == HttpStatus::forbidden);
   CHECK(f.send("POST", "/admin-login/enroll/begin", body,
                {{"Origin", "https://evil.psibase.io"}})
             .status == HttpStatus::forbidden);
   // http is this host's own origin on a localhost name only
   CHECK(f.send("POST", "/admin-login/enroll/begin", body,
                {{"Origin", "http://x-admin.psibase.io"}})
             .status == HttpStatus::forbidden);
   CHECK(f.send("POST", "/admin-login/out", "").status == HttpStatus::forbidden);
   CHECK(f.send("GET", "/admin-login/enroll/begin").status == HttpStatus::methodNotAllowed);
   CHECK(f.send("GET", "/admin-login/nothing").status == HttpStatus::notFound);

   // The right password gives what navigator.credentials.create needs
   {
      auto begin = as<EnrollChallenge>(f.enrollBegin());
      CHECK(begin.challenge.size() == 43);
      CHECK(begin.rpId == adminHost);
      CHECK(begin.rpName == "psibase.io node admin");
      CHECK(begin.user.name == "admin");
      REQUIRE(begin.pubKeyCredParams.size() == 1);
      CHECK(begin.pubKeyCredParams[0].type == "public-key");
      CHECK(begin.pubKeyCredParams[0].alg == -7);
      CHECK(begin.timeout == 300000);
   }
   // Not a password at all
   CHECK(f.post("/admin-login/enroll/begin", "{}").status == HttpStatus::badRequest);
   CHECK(f.post("/admin-login/enroll/begin", "nonsense").status == HttpStatus::badRequest);
   CHECK(f.enrollBegin(std::string(257, 'x')).status == HttpStatus::badRequest);

   // Five wrong tries disarm enrolment, for the right password too
   for (int i = 0; i < 5; ++i)
   {
      CHECK(f.state().armed);
      CHECK(f.enrollBegin("correct horse batterx").status == HttpStatus::forbidden);
   }
   CHECK(!f.state().armed);
   CHECK(f.enrollBegin().status == HttpStatus::conflict);
   CHECK(f.enrollBegin("correct horse batterx").status == HttpStatus::conflict);

   // Until the node starts again
   f.start(password);
   CHECK(f.state().armed);
   CHECK(f.enrollBegin().status == HttpStatus::ok);
}

TEST_CASE("x-admin login: enrolment checks what the browser sends")
{
   Fixture f;
   f.start(password);
   auto key  = b64(f.passkey.pub.data);
   auto auth = authData(adminHost, 0x45);

   auto refused = [&](const HttpReply& reply)
   {
      INFO(text(reply));
      CHECK(reply.status == HttpStatus::badRequest);
      auto state = f.state();
      // Nothing stored, and the password is still good
      CHECK(!state.enrolled);
      CHECK(state.armed);
      CHECK(cookieOf(reply).empty());
   };

   // A challenge nobody issued
   refused(f.enrollFinish(std::string(43, 'A'),
                          clientData("webauthn.create", std::string(43, 'A'), ownOrigin), auth,
                          key));
   {
      // Signed for another origin
      auto c = f.enrollChallenge();
      refused(f.enrollFinish(c, clientData("webauthn.create", c, "https://evil.psibase.io"), auth,
                             key));
   }
   {
      // The wrong ceremony
      auto c = f.enrollChallenge();
      refused(f.enrollFinish(c, clientData("webauthn.get", c, ownOrigin), auth, key));
   }
   {
      // The browser saw another challenge
      auto c     = f.enrollChallenge();
      auto other = f.enrollChallenge();
      refused(f.enrollFinish(c, clientData("webauthn.create", other, ownOrigin), auth, key));
   }
   {
      // A passkey of another host
      auto c = f.enrollChallenge();
      refused(f.enrollFinish(c, clientData("webauthn.create", c, ownOrigin),
                             authData("psibase.io", 0x45), key));
   }
   {
      // The user was present and not verified, verified and not present
      auto c = f.enrollChallenge();
      refused(f.enrollFinish(c, clientData("webauthn.create", c, ownOrigin),
                             authData(adminHost, 0x41), key));
      c = f.enrollChallenge();
      refused(f.enrollFinish(c, clientData("webauthn.create", c, ownOrigin),
                             authData(adminHost, 0x44), key));
   }
   {
      // authenticatorData cut short
      auto c = f.enrollChallenge();
      refused(f.enrollFinish(c, clientData("webauthn.create", c, ownOrigin), auth.substr(0, 36),
                             key));
   }
   {
      // clientDataJSON that is not JSON
      auto c = f.enrollChallenge();
      refused(f.enrollFinish(c, "webauthn.create " + c, auth, key));
   }
   {
      // Not ES256
      auto c = f.enrollChallenge();
      refused(f.enrollFinish(c, clientData("webauthn.create", c, ownOrigin), auth, key, -257));
   }
   {
      // A key that is not a point of the curve
      auto bytes = f.passkey.pub.data;
      bytes.back() ^= 1;
      auto c = f.enrollChallenge();
      refused(f.enrollFinish(c, clientData("webauthn.create", c, ownOrigin), auth, b64(bytes)));
      // A key of another curve
      auto k1 = getSubjectPublicKeyInfo(PrivateKeyInfo::create("secp256k1"));
      c       = f.enrollChallenge();
      refused(
          f.enrollFinish(c, clientData("webauthn.create", c, ownOrigin), auth, b64(k1.data)));
      // Bytes after the key
      bytes = f.passkey.pub.data;
      bytes.push_back(0);
      c = f.enrollChallenge();
      refused(f.enrollFinish(c, clientData("webauthn.create", c, ownOrigin), auth, b64(bytes)));
   }
   {
      // A sign-in challenge cannot exist yet, and an expired one is no good
      auto c     = f.enrollChallenge();
      auto table = XAdmin{}.open<AdminChallengeTable>();
      auto row   = table.get(c);
      REQUIRE(row.has_value());
      CHECK(row->purpose == AdminChallengeRow::enroll);
      row->expires = 1;
      table.put(*row);
      refused(f.enrollFinish(c, clientData("webauthn.create", c, ownOrigin), auth, key));
   }
   {
      // A challenge is good once, also when the try failed
      auto c = f.enrollChallenge();
      refused(f.enrollFinish(c, clientData("webauthn.get", c, ownOrigin), auth, key));
      refused(f.enrollFinish(c, clientData("webauthn.create", c, ownOrigin), auth, key));
   }

   // What a browser sends
   auto reply = f.enroll();
   INFO(text(reply));
   REQUIRE(reply.status == HttpStatus::ok);
   CHECK(!hasHeader(reply, "access-control-allow-origin"));
   auto session = cookieOf(reply);
   CHECK(session.size() == 43);
   {
      auto state = f.state({cookie(session)});
      CHECK(state.enrolled);
      CHECK(!state.armed);
      CHECK(state.signedIn);
   }
   CHECK(!f.state().signedIn);

   // What is kept: the key, and hashes
   {
      auto stored = XAdmin{}.open<AdminPasskeyTable>().get({});
      REQUIRE(stored.has_value());
      CHECK(std::ranges::equal(stored->credentialId, f.passkey.id));
      CHECK(std::ranges::equal(stored->publicKey, f.passkey.pub.data,
                               [](char a, unsigned char b)
                               { return static_cast<unsigned char>(a) == b; }));
      auto spent = XAdmin{}.open<AdminEnrollSpentTable>().get({});
      REQUIRE(spent.has_value());
      CHECK(spent->passwordHash.size() == 64);
      CHECK(spent->passwordHash.find(password) == std::string::npos);
      std::size_t sessions = 0;
      for (auto row : XAdmin{}.open<AdminSessionTable>().getIndex<0>())
      {
         ++sessions;
         CHECK(row.id.size() == 64);
         CHECK(row.id != session);
      }
      CHECK(sessions == 1);
   }

   // Enrolment is closed: the password does nothing now
   CHECK(f.enrollBegin().status == HttpStatus::conflict);
   // ... nor after a restart, with the same password or a new one
   f.start(password);
   CHECK(f.state().enrolled);
   CHECK(!f.state().armed);
   CHECK(f.enrollBegin().status == HttpStatus::conflict);
   f.start("another password, long enough");
   CHECK(f.state().enrolled);
   CHECK(!f.state().armed);
   CHECK(f.enrollBegin("another password, long enough").status == HttpStatus::conflict);
   // The session outlives a restart
   CHECK(f.state({cookie(session)}).signedIn);
}

TEST_CASE("x-admin login: the session is an admin's authority, from the admin host's own pages")
{
   Fixture f;
   f.start(password);
   auto session = cookieOf(f.enroll());
   REQUIRE(session.size() == 43);
   const std::string grant = R"({"account":"alice","admin":true})";

   // Without the cookie, as before
   CHECK(f.send("GET", "/config", "", {remote}).status == HttpStatus::unauthorized);
   CHECK(f.send("POST", "/admin_accounts", grant, {remote}).status == HttpStatus::unauthorized);
   CHECK(f.send("POST", "/admin_accounts", grant, {remote, {"Origin", ownOrigin}}).status ==
         HttpStatus::unauthorized);
   CHECK(!f.state({remote}).authorized);
   // A cookie that is not a session
   CHECK(f.send("GET", "/config", "", {remote, cookie(std::string(43, 'A'))}).status ==
         HttpStatus::unauthorized);
   CHECK(f.send("GET", "/config", "", {remote, cookie("")}).status == HttpStatus::unauthorized);

   // With it: a read
   {
      auto reply = f.send("GET", "/config", "", {remote, cookie(session)});
      CHECK(reply.status == HttpStatus::ok);
      CHECK(!hasHeader(reply, "access-control-allow-origin"));
      auto state = f.state({remote, cookie(session)});
      CHECK(state.signedIn);
      CHECK(state.authorized);
   }
   // A native route is behind the same check (the node answers it, so
   // here it is only not refused)
   CHECK(f.send("GET", "/native/admin/status", "", {remote}).status == HttpStatus::unauthorized);

   // A change needs the admin host's own Origin as well
   CHECK(f.send("POST", "/admin_accounts", grant, {remote, cookie(session)}).status ==
         HttpStatus::unauthorized);
   CHECK(f.send("POST", "/admin_accounts", grant,
                {remote, cookie(session), {"Origin", "https://evil.psibase.io"}})
             .status == HttpStatus::unauthorized);
   CHECK(f.send("POST", "/admin_accounts", grant,
                {remote, cookie(session), {"Origin", "https://psibase.io"}})
             .status == HttpStatus::unauthorized);
   CHECK(f.send("POST", "/admin_accounts", grant, {remote, cookie(session), {"Origin", "null"}})
             .status == HttpStatus::unauthorized);
   CHECK(as<std::vector<AccountNumber>>(f.send("GET", "/admin_accounts")).empty());
   {
      auto reply =
          f.send("POST", "/admin_accounts", grant, {remote, cookie(session), {"Origin", ownOrigin}});
      CHECK(reply.status == HttpStatus::ok);
      CHECK(!hasHeader(reply, "access-control-allow-origin"));
      CHECK(as<std::vector<AccountNumber>>(f.send("GET", "/admin_accounts")) ==
            std::vector{AccountNumber{"alice"}});
   }
   // So does a protocol upgrade (the log stream), though it is a GET
   CHECK(f.send("GET", "/config", "", {remote, cookie(session), {"Upgrade", "websocket"}})
             .status == HttpStatus::unauthorized);
   CHECK(f.send("GET", "/config", "",
                {remote, cookie(session), {"Upgrade", "websocket"}, {"Origin", ownOrigin}})
             .status == HttpStatus::ok);

   // The cookie is the admin host's: it is nothing on another host
   CHECK(f.send("GET", "/identity_gate", "", {remote}, "x-http.psibase.io").status ==
         HttpStatus::unauthorized);
   CHECK(f.send("GET", "/identity_gate", "", {remote, cookie(session)}, "x-http.psibase.io")
             .status == HttpStatus::unauthorized);

   // The local connection needs no cookie and no Origin, as before
   CHECK(f.send("POST", "/admin_accounts", R"({"account":"alice","admin":false})").status ==
         HttpStatus::ok);

   // Signing out forgets the session
   CHECK(f.send("POST", "/admin-login/out", "", {cookie(session)}).status ==
         HttpStatus::forbidden);
   CHECK(f.state({cookie(session)}).signedIn);
   {
      auto reply = f.post("/admin-login/out", "", {cookie(session)});
      CHECK(reply.status == HttpStatus::noContent);
      bool cleared = false;
      for (const auto& header : reply.headers)
         if (header.matches("set-cookie") && header.value.starts_with("__Host-ADMIN=;") &&
             header.value.find("Max-Age=0") != std::string::npos)
            cleared = true;
      CHECK(cleared);
   }
   CHECK(!f.state({cookie(session)}).signedIn);
   CHECK(f.send("GET", "/config", "", {remote, cookie(session)}).status ==
         HttpStatus::unauthorized);
}

TEST_CASE("x-admin login: signing in with the passkey")
{
   Fixture f;
   CHECK(f.post("/admin-login/begin", "{}").status == HttpStatus::conflict);
   f.start(password);
   REQUIRE(f.enroll().status == HttpStatus::ok);
   auto auth = authData(adminHost, 0x05);

   auto refused = [&](const HttpReply& reply)
   {
      INFO(text(reply));
      CHECK(reply.status == HttpStatus::forbidden);
      CHECK(cookieOf(reply).empty());
   };
   auto get = [](const std::string& c, const std::string& origin = ownOrigin)
   { return clientData("webauthn.get", c, origin); };

   {
      auto begin = as<SignInChallenge>(f.post("/admin-login/begin", "{}"));
      CHECK(begin.challenge.size() == 43);
      CHECK(begin.rpId == adminHost);
      CHECK(begin.credentialIds == std::vector{b64("credential-one")});
      CHECK(begin.timeout == 120000);
   }
   CHECK(f.send("POST", "/admin-login/begin", "{}").status == HttpStatus::forbidden);
   CHECK(f.send("POST", "/admin-login/finish", "{}").status == HttpStatus::forbidden);

   {
      // Another key
      Passkey other;
      auto    c = f.signInChallenge();
      refused(f.signInFinish(c, get(c), auth, other.sign(auth, get(c))));
   }
   {
      // clientDataJSON changed after it was signed
      auto c      = f.signInChallenge();
      auto signed_ = get(c);
      auto sent    = std::format(
          R"({{"type":"webauthn.get","challenge":"{}","origin":"{}","crossOrigin":false,"x":1}})", c,
          ownOrigin);
      refused(f.signInFinish(c, sent, auth, f.passkey.sign(auth, signed_)));
   }
   {
      // authenticatorData changed after it was signed
      auto c       = f.signInChallenge();
      auto changed = auth;
      changed.back() = 1;
      refused(f.signInFinish(c, get(c), changed, f.passkey.sign(auth, get(c))));
   }
   {
      // Signed for another origin, by a page that got the user to use the passkey
      auto c      = f.signInChallenge();
      auto client = get(c, "https://evil.psibase.io");
      refused(f.signInFinish(c, client, auth, f.passkey.sign(auth, client)));
   }
   {
      // Signed inside another site's page
      auto c      = f.signInChallenge();
      auto client = std::format(
          R"({{"type":"webauthn.get","challenge":"{}","origin":"{}","crossOrigin":true}})", c,
          ownOrigin);
      refused(f.signInFinish(c, client, auth, f.passkey.sign(auth, client)));
   }
   {
      // The enrolment ceremony's type
      auto c      = f.signInChallenge();
      auto client = clientData("webauthn.create", c, ownOrigin);
      refused(f.signInFinish(c, client, auth, f.passkey.sign(auth, client)));
   }
   {
      // Another challenge than the one named
      auto c      = f.signInChallenge();
      auto other  = f.signInChallenge();
      auto client = get(other);
      refused(f.signInFinish(c, client, auth, f.passkey.sign(auth, client)));
   }
   {
      // For another host
      auto c     = f.signInChallenge();
      auto wrong = authData("psibase.io", 0x05);
      refused(f.signInFinish(c, get(c), wrong, f.passkey.sign(wrong, get(c))));
   }
   {
      // Present and not verified; verified and not present
      for (unsigned char flags : {0x01, 0x04, 0x00})
      {
         auto c     = f.signInChallenge();
         auto wrong = authData(adminHost, flags);
         refused(f.signInFinish(c, get(c), wrong, f.passkey.sign(wrong, get(c))));
      }
   }
   {
      // Not the enrolled credential
      auto c = f.signInChallenge();
      refused(f.signInFinish(c, get(c), auth, f.passkey.sign(auth, get(c)), "credential-two"));
   }
   {
      // Signatures that are not the one DER encoding
      auto good = f.passkey.sign(auth, get("x"));
      for (auto bad : {good + std::string(1, '\0'),             // bytes after it
                       good.substr(0, good.size() - 1),         // cut short
                       std::string("\x30\x06\x02\x01\x00\x02\x01\x01", 8),  // r = 0
                       std::string("\x30\x08\x02\x02\x00\x01\x02\x02\x00\x01", 10),  // padded
                       std::string("\x30\x06\x02\x01\x81\x02\x01\x01", 8),  // negative
                       std::string(64, '\x01'),                 // r || s, not DER
                       std::string()})
      {
         auto c = f.signInChallenge();
         refused(f.signInFinish(c, get(c), auth, bad));
      }
      // Too long to be looked at
      auto c = f.signInChallenge();
      refused(f.signInFinish(c, get(c), auth, std::string(81, '\x30')));
   }
   {
      // Expired
      auto c     = f.signInChallenge();
      auto table = XAdmin{}.open<AdminChallengeTable>();
      auto row   = table.get(c);
      REQUIRE(row.has_value());
      CHECK(row->purpose == AdminChallengeRow::signIn);
      row->expires = 1;
      table.put(*row);
      refused(f.signInFinish(c, get(c), auth, f.passkey.sign(auth, get(c))));
   }
   {
      // Not a body
      refused(f.post("/admin-login/finish", "{}"));
      refused(f.post("/admin-login/finish", std::string(20000, ' ')));
   }

   // The real thing, and then the same message again
   {
      auto c         = f.signInChallenge();
      auto signature = f.passkey.sign(auth, get(c));
      auto reply     = f.signInFinish(c, get(c), auth, signature);
      INFO(text(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      auto session = cookieOf(reply);
      CHECK(session.size() == 43);
      CHECK(f.state({cookie(session)}).signedIn);
      CHECK(f.send("GET", "/config", "", {remote, cookie(session)}).status == HttpStatus::ok);
      refused(f.signInFinish(c, get(c), auth, signature));
   }
   // A failed try uses the challenge up too
   {
      auto c = f.signInChallenge();
      refused(f.signInFinish(c, get(c), auth, std::string(8, '\x30')));
      refused(f.signInFinish(c, get(c), auth, f.passkey.sign(auth, get(c))));
   }
   // An authenticator need not give the low-S form
   {
      auto c     = f.signInChallenge();
      auto reply = f.signInFinish(c, get(c), auth, f.passkey.signHighS(auth, get(c)));
      INFO(text(reply));
      CHECK(reply.status == HttpStatus::ok);
   }

   // At most 16 challenges are outstanding: the oldest gives way
   {
      auto first = f.signInChallenge();
      for (int i = 0; i < 20; ++i)
         f.signInChallenge();
      CHECK(challengeCount() == 16);
      refused(f.signInFinish(first, get(first), auth, f.passkey.sign(auth, get(first))));
   }
   // At most 16 sessions: the oldest gives way
   {
      auto oldest = cookieOf(f.signIn());
      REQUIRE(oldest.size() == 43);
      CHECK(f.state({cookie(oldest)}).signedIn);
      std::string newest;
      for (int i = 0; i < 16; ++i)
         newest = cookieOf(f.signIn());
      CHECK(!f.state({cookie(oldest)}).signedIn);
      CHECK(f.state({cookie(newest)}).signedIn);
      std::size_t sessions = 0;
      for (auto row : XAdmin{}.open<AdminSessionTable>().getIndex<0>())
         ++sessions;
      CHECK(sessions == 16);
   }
}

TEST_CASE("x-admin login: only the reset argument displaces the passkey")
{
   Fixture f;
   f.start(password);
   auto session = cookieOf(f.enroll());
   REQUIRE(session.size() == 43);
   f.signInChallenge();

   // A start without it changes nothing
   f.start(password);
   CHECK(f.state({cookie(session)}).signedIn);
   CHECK(f.state().enrolled);
   // ... but the challenges of the last run are gone
   CHECK(challengeCount() == 0);

   // With it: no passkey, no session, and the same password arms again
   f.start(password, true);
   {
      auto state = f.state({cookie(session)});
      CHECK(!state.enrolled);
      CHECK(!state.signedIn);
      CHECK(state.armed);
   }
   CHECK(f.send("GET", "/config", "", {remote, cookie(session)}).status ==
         HttpStatus::unauthorized);
   CHECK(f.post("/admin-login/begin", "{}").status == HttpStatus::conflict);

   // Another passkey can be enrolled, and the first no longer signs in
   Passkey first = f.passkey;
   f.passkey     = Passkey{};
   REQUIRE(f.enroll().status == HttpStatus::ok);
   {
      auto c      = f.signInChallenge();
      auto client = clientData("webauthn.get", c, ownOrigin);
      auto auth   = authData(adminHost, 0x05);
      CHECK(f.signInFinish(c, client, auth, first.sign(auth, client)).status ==
            HttpStatus::forbidden);
   }
   CHECK(f.signIn().status == HttpStatus::ok);

   // With the argument and no password: nothing is enrolled and nobody can enrol
   f.start("", true);
   CHECK(!f.state().enrolled);
   CHECK(!f.state().armed);
   CHECK(f.enrollBegin().status == HttpStatus::conflict);
}

TEST_CASE("x-admin login: on a node with a chain")
{
   DefaultTestChain t;
   auto             get = [&](std::vector<HttpHeader> headers)
   {
      return as<State>(t.http(HttpRequest{.host    = adminHost,
                                          .method  = "GET",
                                          .target  = "/admin-login/state",
                                          .headers = std::move(headers)}));
   };
   CHECK(get({}).authorized);
   auto state = get({remote});
   CHECK(!state.authorized);
   CHECK(!state.enrolled);
   CHECK(!state.armed);
   CHECK(state.rootHost == "psibase.io");
}

TEST_CASE("x-admin login: a token for the node's other local services")
{
   Fixture f;
   f.start(password);
   auto session = cookieOf(f.enroll());
   REQUIRE(session.size() == 43);

   // Without a token those services are as they were
   CHECK(!f.peers(""));
   CHECK(!f.packages(""));
   CHECK(f.send("GET", "/peers", "", {}, "x-peers.psibase.io").status == HttpStatus::ok);
   // ... and the cookie is nothing there
   CHECK(f.send("GET", "/peers", "", {remote, cookie(session), {"Origin", ownOrigin}},
                "x-peers.psibase.io")
             .status == HttpStatus::unauthorized);

   // Who may ask for one: an admin, from the admin host's own page
   CHECK(f.askToken({remote}).status == HttpStatus::unauthorized);
   CHECK(f.askToken({remote, cookie(std::string(43, 'A'))}).status == HttpStatus::unauthorized);
   CHECK(f.send("POST", "/admin-login/token", "", {remote, cookie(session)}).status ==
         HttpStatus::forbidden);
   CHECK(f.send("POST", "/admin-login/token", "",
                {remote, cookie(session), {"Origin", "https://evil.psibase.io"}})
             .status == HttpStatus::forbidden);
   CHECK(f.send("POST", "/admin-login/token", "").status == HttpStatus::forbidden);
   CHECK(f.send("GET", "/admin-login/token", "", {remote, cookie(session)}).status ==
         HttpStatus::methodNotAllowed);
   std::string mine;
   {
      auto reply = f.askToken({remote, cookie(session)});
      CHECK(!hasHeader(reply, "access-control-allow-origin"));
      CHECK(hasHeader(reply, "cache-control"));
      auto issued = as<IssuedToken>(reply);
      CHECK(issued.token.size() == 43);
      auto now = nowSeconds();
      CHECK(issued.expires > now + 590);
      CHECK(issued.expires <= now + 600);
      mine = issued.token;
      // Kept as a hash
      for (auto row : XAdmin{}.open<AdminTokenTable>().getIndex<0>())
      {
         CHECK(row.id.size() == 64);
         CHECK(row.id != mine);
         CHECK(row.session.size() == 64);
      }
   }
   // The local connection is an admin too; its token belongs to no session
   auto local = f.token();

   // With the admin page's Origin, on two services
   CHECK(f.peers(mine));
   CHECK(f.packages(mine));
   CHECK(f.peers(local));
   CHECK(f.packages(local));
   CHECK(f.use("x-packages", "/nothing", mine, ownOrigin, "POST") == HttpStatus::notFound);
   // From any other page, or none, it is nothing
   for (std::string origin :
        {"", "https://evil.psibase.io", "https://x-peers.psibase.io", "https://psibase.io",
         "http://x-admin.psibase.io", "https://x-admin.psibase.io:8080", "null"})
   {
      INFO(origin);
      CHECK(!f.peers(mine, origin));
      CHECK(!f.packages(mine, origin));
   }
   // What is not a token: 401, as for no credentials
   CHECK(!f.peers(std::string(43, 'A')));
   CHECK(!f.peers("short"));
   CHECK(!f.peers(mine + "A"));
   CHECK(!f.peers(session));
   CHECK(f.send("GET", "/peers", "",
                {remote, {"Authorization", "Bearer " + mine}, {"Origin", ownOrigin}},
                "x-peers.psibase.io")
             .status == HttpStatus::unauthorized);

   CHECK(f.send("GET", "/peers", "",
                {remote, {"Authorization", "Basic padm." + mine}, {"Origin", ownOrigin}},
                "x-peers.psibase.io")
             .status == HttpStatus::unauthorized);

   // On the admin host itself a token is nothing, with any Origin or
   // none: it is no way round the rule for the cookie
   const std::string grant = R"({"account":"alice","admin":true})";
   const HttpHeader  bearer{"Authorization", "Bearer padm." + mine};
   CHECK(f.send("POST", "/admin_accounts", grant, {remote, bearer}).status ==
         HttpStatus::unauthorized);
   CHECK(f.send("POST", "/admin_accounts", grant,
                {remote, bearer, {"Origin", "https://evil.psibase.io"}})
             .status == HttpStatus::unauthorized);
   CHECK(f.send("POST", "/admin_accounts", grant, {remote, bearer, {"Origin", ownOrigin}})
             .status == HttpStatus::unauthorized);
   CHECK(f.send("GET", "/config", "", {remote, bearer, {"Origin", ownOrigin}}).status ==
         HttpStatus::unauthorized);
   CHECK(f.askToken({remote, bearer}).status == HttpStatus::unauthorized);
   // ... and with the cookie the cookie's rule stands
   CHECK(f.send("POST", "/admin_accounts", grant, {remote, bearer, cookie(session)}).status ==
         HttpStatus::unauthorized);
   CHECK(as<std::vector<AccountNumber>>(f.send("GET", "/admin_accounts")).empty());

   // At most 8 for a session, and 8 for the callers without one: the oldest gives way
   {
      std::string last;
      for (int i = 0; i < 8; ++i)
         last = f.token({remote, cookie(session)});
      CHECK(!f.peers(mine));
      CHECK(f.peers(last));
      CHECK(f.peers(local));
      for (int i = 0; i < 8; ++i)
         last = f.token();
      CHECK(!f.peers(local));
      CHECK(f.peers(last));
      local = last;
      std::size_t ofSession = 0, ofNone = 0;
      for (auto row : XAdmin{}.open<AdminTokenTable>().getIndex<0>())
         ++(row.session.empty() ? ofNone : ofSession);
      CHECK(ofSession == 8);
      CHECK(ofNone == 8);
      mine = f.token({remote, cookie(session)});
   }

   // Expired
   {
      auto tok   = f.token({remote, cookie(session)});
      auto table = XAdmin{}.open<AdminTokenTable>();
      REQUIRE(f.peers(tok));
      std::vector<AdminTokenRow> rows;
      for (auto row : table.getIndex<0>())
         rows.push_back(row);
      std::ranges::sort(rows, {}, &AdminTokenRow::created);
      auto newest    = rows.back();
      newest.expires = 1;
      table.put(newest);
      CHECK(!f.peers(tok));
      CHECK(f.peers(mine));
   }

   // A restart leaves them
   f.start(password);
   CHECK(f.peers(mine));
   CHECK(f.peers(local));

   // Signing out ends the session's tokens at once, and no others
   auto second = cookieOf(f.signIn());
   REQUIRE(second.size() == 43);
   auto other = f.token({remote, cookie(second)});
   CHECK(f.post("/admin-login/out", "", {cookie(session)}).status == HttpStatus::noContent);
   CHECK(!f.peers(mine));
   CHECK(!f.packages(mine));
   CHECK(f.peers(other));
   CHECK(f.peers(local));

   // A session that has expired takes its tokens with it
   {
      auto sessions = XAdmin{}.open<AdminSessionTable>();
      std::vector<AdminSessionRow> rows;
      for (auto row : sessions.getIndex<0>())
         rows.push_back(row);
      REQUIRE(rows.size() == 1);
      auto saved      = rows[0];
      rows[0].expires = 1;
      sessions.put(rows[0]);
      CHECK(!f.peers(other));
      CHECK(f.peers(local));
      sessions.put(saved);
      CHECK(f.peers(other));
   }

   // The reset forgets every token
   f.start(password, true);
   CHECK(!f.peers(other));
   CHECK(!f.peers(local));
   std::size_t left = 0;
   for (auto row : XAdmin{}.open<AdminTokenTable>().getIndex<0>())
      ++left;
   CHECK(left == 0);
}

TEST_CASE("x-admin login: tokens and the chain's own tokens on a node with a chain")
{
   DefaultTestChain chain;
   Fixture          f(chain);
   f.setPassword(password);
   auto session = cookieOf(f.enroll());
   REQUIRE(session.size() == 43);

   // The chain's admin routes take a chain token for the account x-admin
   auto stats = [&](const std::string& chainToken)
   {
      std::vector<HttpHeader> headers{remote};
      if (!chainToken.empty())
         headers.push_back({"Authorization", "Bearer " + chainToken});
      auto status = f.send("GET", "/stats", "", std::move(headers), "transact.psibase.io").status;
      CHECK((status == HttpStatus::ok || status == HttpStatus::unauthorized));
      return status == HttpStatus::ok;
   };
   CHECK(!stats(""));

   // As before for a caller without an admin session: a token of 30 days
   auto standing = as<ChainLogin>(f.send("GET", "/admin_login"));
   CHECK(standing.token_type == "bearer");
   CHECK(!standing.expires.has_value());
   CHECK(stats(standing.access_token));
   CHECK(f.send("GET", "/admin_login", "", {remote}).status == HttpStatus::unauthorized);

   // For an admin session: ten minutes at most
   auto now   = nowSeconds();
   auto first = as<ChainLogin>(f.send("GET", "/admin_login", "", {remote, cookie(session)}));
   REQUIRE(first.expires.has_value());
   CHECK(*first.expires > now + 590);
   CHECK(*first.expires <= now + 601);
   CHECK(stats(first.access_token));
   auto second = as<ChainLogin>(f.send("GET", "/admin_login", "", {remote, cookie(session)}));
   CHECK(second.access_token != first.access_token);
   CHECK(stats(second.access_token));

   // A padm token does its work here too, and is nobody to the chain
   auto tok = f.token({remote, cookie(session)});
   CHECK(f.peers(tok));
   CHECK(!f.peers(""));
   CHECK(!stats("padm." + tok));

   // An appointed account's own token is what it was, with or without one
   auto alice = chain.addAccount("alice");
   REQUIRE(f.send("POST", "/admin_accounts", R"({"account":"alice","admin":true})").status ==
           HttpStatus::ok);
   auto aliceToken = chain.login(alice, SystemService::Accounts::service);
   const HttpHeader asAlice{"Authorization", "Bearer " + aliceToken};
   CHECK(f.send("GET", "/config", "", {remote, asAlice}).status == HttpStatus::ok);
   CHECK(f.send("GET", "/peers", "", {remote, asAlice}, "x-peers.psibase.io").status ==
         HttpStatus::ok);
   CHECK(f.send("GET", "/peers", "", {remote, asAlice, {"Origin", ownOrigin}},
                "x-peers.psibase.io")
             .status == HttpStatus::ok);
   // An account that is not appointed is refused as before: known, not allowed
   auto bob      = chain.addAccount("bob");
   auto bobToken = chain.login(bob, SystemService::Accounts::service);
   CHECK(f.send("GET", "/config", "", {remote, {"Authorization", "Bearer " + bobToken}}).status ==
         HttpStatus::forbidden);
   CHECK(f.send("GET", "/config", "", {remote, {"Authorization", "Bearer padm." + tok}}).status ==
         HttpStatus::unauthorized);

   // Signing out leaves nothing of the session usable
   CHECK(f.post("/admin-login/out", "", {cookie(session)}).status == HttpStatus::noContent);
   CHECK(!stats(first.access_token));
   CHECK(!stats(second.access_token));
   CHECK(!f.peers(tok));
   CHECK(f.send("GET", "/admin_login", "", {remote, cookie(session)}).status ==
         HttpStatus::unauthorized);
   // ... and what was not the session's is as it was
   CHECK(stats(standing.access_token));
   CHECK(f.send("GET", "/config", "", {remote, asAlice}).status == HttpStatus::ok);
}

TEST_CASE("x-admin: an appointed account's session by cookie acts only from the admin's own pages")
{
   DefaultTestChain chain;
   Fixture          f(chain);
   f.setPassword(password);
   REQUIRE(cookieOf(f.enroll()).size() == 43);

   auto alice = chain.addAccount("alice");
   REQUIRE(f.send("POST", "/admin_accounts", R"({"account":"alice","admin":true})").status ==
           HttpStatus::ok);
   auto             aliceToken = chain.login(alice, SystemService::Accounts::service);
   const HttpHeader byCookie{"Cookie", "__Host-SESSION=" + aliceToken};
   const HttpHeader byBearer{"Authorization", "Bearer " + aliceToken};
   // By the node's socket: what is there, whoever asked for a change
   auto admins = [&] { return text(f.send("GET", "/admin_accounts")); };
   const std::string appoint = R"({"account":"bob","admin":true})";
   const std::string dismiss = R"({"account":"bob","admin":false})";
   const auto        before  = admins();
   CHECK(before.find("alice") != std::string::npos);
   CHECK(before.find("bob") == std::string::npos);

   // The requests below carry the content type and body that the route
   // takes (send() names application/json for a body), so nothing but the
   // authority of the request decides them: a browser would have asked
   // first (a preflight); a client that does not ask is what is tested.

   // A plain read with the cookie is answered, to a page that cannot read it
   CHECK(f.send("GET", "/config", "", {remote, byCookie}).status == HttpStatus::ok);
   {
      auto reply =
          f.send("GET", "/config", "", {remote, byCookie, {"Origin", "https://evil.psibase.io"}});
      CHECK(reply.status == HttpStatus::ok);
      CHECK(!hasHeader(reply, "Access-Control-Allow-Origin"));
   }

   // Anything more, from a page that is not the admin host's: refused
   for (std::string origin :
        {"https://evil.psibase.io", "null", "https://x-peers.psibase.io", "https://psibase.io",
         "http://x-admin.psibase.io", "https://x-admin.psibase.io.evil.example", ""})
   {
      INFO("Origin: " << origin);
      std::vector<HttpHeader> headers{remote, byCookie};
      if (!origin.empty())
         headers.push_back({"Origin", origin});
      CHECK(f.send("POST", "/admin_accounts", appoint, headers).status == HttpStatus::forbidden);
      CHECK(admins() == before);
      CHECK(f.send("PUT", "/config", "{}", headers).status == HttpStatus::forbidden);
      // A protocol upgrade is not a plain read
      auto upgrade = headers;
      upgrade.push_back({"Upgrade", "websocket"});
      CHECK(f.send("GET", "/config", "", upgrade).status == HttpStatus::forbidden);
   }
   // ... on another local service's host too, where the admin host's
   // page is the one that may (x-packages has nothing at /nothing: an
   // admin is told so, anyone else is refused before that)
   auto elsewhere = [&](const std::string& origin)
   {
      std::vector<HttpHeader> headers{remote, byCookie};
      if (!origin.empty())
         headers.push_back({"Origin", origin});
      return f.send("POST", "/nothing", "{}", std::move(headers), "x-packages.psibase.io").status;
   };
   CHECK(elsewhere("https://evil.psibase.io") == HttpStatus::forbidden);
   CHECK(elsewhere("https://x-peers.psibase.io") == HttpStatus::forbidden);
   CHECK(elsewhere("") == HttpStatus::forbidden);
   CHECK(elsewhere(ownOrigin) != HttpStatus::forbidden);
   CHECK(elsewhere(ownOrigin) != HttpStatus::unauthorized);
   CHECK(elsewhere("https://x-packages.psibase.io") != HttpStatus::forbidden);
   CHECK(f.send("GET", "/peers", "", {remote, byCookie}, "x-peers.psibase.io").status ==
         HttpStatus::ok);

   // From the admin host's own page: accepted
   CHECK(f.send("POST", "/admin_accounts", appoint, {remote, byCookie, {"Origin", ownOrigin}})
             .status == HttpStatus::ok);
   CHECK(admins().find("bob") != std::string::npos);

   // A token attached by the caller (a tool, the command line) is as it was
   CHECK(f.send("POST", "/admin_accounts", dismiss, {remote, byBearer}).status == HttpStatus::ok);
   CHECK(admins() == before);
   CHECK(f.send("POST", "/admin_accounts", appoint,
                {remote, byBearer, {"Origin", "https://evil.psibase.io"}})
             .status == HttpStatus::ok);
   CHECK(admins().find("bob") != std::string::npos);
   // ... also when a cookie comes along with it
   CHECK(f.send("POST", "/admin_accounts", dismiss,
                {remote, byBearer, byCookie, {"Origin", "https://evil.psibase.io"}})
             .status == HttpStatus::ok);
   CHECK(admins() == before);
}

TEST_CASE("x-admin login: on a node administered by passkey only the socket is an admin by itself")
{
   // The tester's connection is the node's UNIX socket. What a TCP
   // connection gets is tested against a real node (test_admin_login.py);
   // here: the socket stays an admin, and the header by which a proxy
   // names a user stops making one.
   Fixture f;
   f.setEnv("PSIBASE_USERNAME_FIELD", "X-Remote-User");
   const HttpHeader named{"X-Remote-User", "somebody"};

   // No passkey and no password variable: as it always was
   CHECK(f.send("GET", "/config").status == HttpStatus::ok);
   CHECK(f.send("GET", "/config", "", {remote}).status == HttpStatus::unauthorized);
   CHECK(f.send("GET", "/config", "", {remote, named}).status == HttpStatus::ok);
   CHECK(f.state({remote, named}).authorized);

   // The variable is there, armed or not
   for (std::string value : {password, std::string("short"), std::string()})
   {
      INFO(value);
      f.start(value);
      CHECK(f.send("GET", "/config").status == HttpStatus::ok);
      CHECK(f.state().authorized);
      CHECK(f.send("GET", "/peers", "", {}, "x-peers.psibase.io").status == HttpStatus::ok);
      CHECK(f.send("GET", "/config", "", {remote}).status == HttpStatus::unauthorized);
      CHECK(f.send("GET", "/config", "", {remote, named}).status == HttpStatus::unauthorized);
      CHECK(!f.state({remote, named}).authorized);
      CHECK(f.send("GET", "/peers", "", {remote, named}, "x-peers.psibase.io").status ==
            HttpStatus::unauthorized);
   }

   // Locked out by wrong tries: no more open than before
   f.start(password);
   for (int i = 0; i < 5; ++i)
      CHECK(f.enrollBegin("correct horse batterx").status == HttpStatus::forbidden);
   CHECK(!f.state().armed);
   CHECK(f.send("GET", "/config", "", {remote, named}).status == HttpStatus::unauthorized);
   CHECK(f.send("GET", "/config").status == HttpStatus::ok);
}

TEST_CASE("x-admin login: a node that listens on TCP starts only with a passkey or the means to enrol one")
{
   Fixture           f;
   const std::string http  = R"([{"protocol":"local","path":"/tmp/socket"},{"protocol":"http","address":"127.0.0.1","port":8080}])";
   const std::string https = R"([{"protocol":"http","address":"0.0.0.0","port":8080},{"protocol":"https","address":"0.0.0.0","port":8443}])";
   const std::string local = R"([{"protocol":"local","path":"/tmp/socket"}])";

   auto refused = [&](const std::optional<std::string>& error, std::string_view why)
   {
      REQUIRE(error.has_value());
      INFO(*error);
      CHECK(error->find(why) != std::string::npos);
      CHECK(error->find("no admin passkey") != std::string::npos);
      CHECK(error->find("at least 16 characters") != std::string::npos);
      CHECK(error->find("--admin-reset-passkey") != std::string::npos);
      CHECK(error->find(password) == std::string::npos);
   };

   // Neither a passkey nor a password
   refused(f.startListening("", http), "PSIBASE_ADMIN_ENROLL_PASSWORD is not set");
   refused(f.startListening("fifteen chars..", http), "is too short");
   refused(f.startListening(std::string(257, 'x'), http), "is too long");
   // Where the admin page is: the https listener's port, if there is one
   {
      auto error = f.startListening("", https);
      REQUIRE(error.has_value());
      CHECK(error->find("https://x-admin.psibase.io:8443/ ") != std::string::npos);
      error = f.startListening("", http);
      REQUIRE(error.has_value());
      CHECK(error->find("https://x-admin.psibase.io/ (this node has no https listener") !=
            std::string::npos);
      error = f.startListening("", R"([{"protocol":"https","address":"::","port":443}])");
      REQUIRE(error.has_value());
      CHECK(error->find("https://x-admin.psibase.io/ ") != std::string::npos);
   }
   // On a UNIX socket alone, or with no listener: it starts with nothing
   CHECK(!f.startListening("", local).has_value());
   CHECK(!f.startListening("", "[]").has_value());
   CHECK(!f.startListening("fifteen chars..", local).has_value());

   // A password that can enrol
   CHECK(!f.startListening(password, http).has_value());
   CHECK(f.state().armed);
   REQUIRE(f.enroll().status == HttpStatus::ok);

   // A passkey: with no password, with the spent one, with a bad one
   CHECK(!f.startListening("", http).has_value());
   CHECK(!f.startListening(password, https).has_value());
   CHECK(!f.startListening("short", http).has_value());
   CHECK(f.state().enrolled);

   // The password was used and the passkey is gone (which no route does;
   // the row is taken out here): the same password does not arm again
   {
      auto table = XAdmin{}.open<AdminPasskeyTable>();
      auto row   = table.get({});
      REQUIRE(row.has_value());
      table.remove(*row);
      CHECK(!f.state().enrolled);
      CHECK(!f.state().armed);
      refused(f.startListening(password, http), "was already used");
      CHECK(!f.startListening(password, local).has_value());
      CHECK(!f.startListening("another password, long enough", http).has_value());
      CHECK(f.state().armed);
      table.put(*row);
   }

   // The reset comes first: without a password the node then stops
   CHECK(f.state().enrolled);
   {
      auto error = f.startListening("", http, true);
      refused(error, "is not set");
      CHECK(error->find("forgot the passkey") != std::string::npos);
   }
   // With one, it starts and enrolment is open: the reset forgot the spent password too
   CHECK(!f.startListening(password, http, true).has_value());
   CHECK(!f.state().enrolled);
   CHECK(f.state().armed);
}

TEST_CASE("x-admin login: the admin page's browser can use the other local services")
{
   // What a browser does for a request that carries the token: first a
   // preflight (OPTIONS, with no credentials), then the request. It lets
   // the page read an answer, a refusal included, only if the answer
   // names the page's origin.
   Fixture f;
   f.start(password);
   auto session = cookieOf(f.enroll());
   REQUIRE(session.size() == 43);
   auto tok = f.token({remote, cookie(session)});

   auto header = [](const HttpReply& reply, std::string_view name) -> std::string
   {
      for (const auto& h : reply.headers)
         if (h.matches(name))
            return h.value;
      return {};
   };

   struct Route
   {
      std::string service;
      std::string method;
      std::string target;
      // What an admin gets
      HttpStatus  status;
   };
   for (const auto& route : {
            Route{"x-peers", "GET", "/peers", HttpStatus::ok},
            Route{"x-packages", "POST", "/nothing", HttpStatus::notFound},
            Route{"x-http", "GET", "/identity_gate", HttpStatus::ok},
            Route{"x-http", "GET", "/transport_policy", HttpStatus::ok},
            Route{"x-signup", "GET", "/config", HttpStatus::ok},
            Route{"x-sites", "PUT", "/admin-page-test.txt", HttpStatus::ok},
            Route{"x-sites", "DELETE", "/admin-page-test.txt", HttpStatus::ok},
        })
   {
      INFO(route.service << " " << route.method << " " << route.target);
      auto host = route.service + ".psibase.io";
      auto body = route.method == "PUT" ? std::string("text") : std::string();

      // The preflight, from the admin page
      {
         auto reply = f.send("OPTIONS", route.target, "",
                             {remote,
                              {"Origin", ownOrigin},
                              {"Access-Control-Request-Method", route.method},
                              {"Access-Control-Request-Headers", "authorization, content-type"}},
                             host);
         CHECK(static_cast<int>(reply.status) / 100 == 2);
         CHECK(header(reply, "access-control-allow-origin") == ownOrigin);
         CHECK(header(reply, "access-control-allow-headers") == "Content-Type, Authorization");
         CHECK(header(reply, "access-control-allow-methods").find(route.method) !=
               std::string::npos);
         CHECK(header(reply, "access-control-allow-credentials") == "true");
      }
      // ... and from any other page
      for (std::string origin : {"https://evil.psibase.io", "https://psibase.io"})
      {
         auto reply = f.send("OPTIONS", route.target, "",
                             {remote,
                              {"Origin", origin},
                              {"Access-Control-Request-Method", route.method},
                              {"Access-Control-Request-Headers", "authorization, content-type"}},
                             host);
         CHECK(header(reply, "access-control-allow-origin") == "");
      }
      // The request without a token: refused, and the page can read that
      {
         auto reply = f.send(route.method, route.target, body, {remote, {"Origin", ownOrigin}}, host);
         CHECK(reply.status == HttpStatus::unauthorized);
         CHECK(header(reply, "access-control-allow-origin") == ownOrigin);
         CHECK(header(reply, "access-control-allow-headers") == "Content-Type, Authorization");
         // Nobody else can
         reply = f.send(route.method, route.target, body,
                        {remote, {"Origin", "https://evil.psibase.io"}}, host);
         CHECK(reply.status == HttpStatus::unauthorized);
         CHECK(header(reply, "access-control-allow-origin") == "");
         reply = f.send(route.method, route.target, body, {remote}, host);
         CHECK(reply.status == HttpStatus::unauthorized);
         CHECK(header(reply, "access-control-allow-origin") == "");
      }
      // With the token
      {
         auto reply = f.send(route.method, route.target, body,
                             {remote,
                              {"Origin", ownOrigin},
                              {"Authorization", "Bearer padm." + tok}},
                             host);
         CHECK(reply.status == route.status);
         if (route.status == HttpStatus::ok)
            CHECK(header(reply, "access-control-allow-origin") == ownOrigin);
      }
   }

   // On the admin host itself the page is same-origin: a refusal there names no origin
   {
      auto reply = f.send("GET", "/config", "", {remote, {"Origin", ownOrigin}});
      CHECK(reply.status == HttpStatus::unauthorized);
      CHECK(header(reply, "access-control-allow-origin") == "");
   }
   // A caller that is no browser is answered as before
   CHECK(f.send("GET", "/identity_gate", "", {}, "x-http.psibase.io").status == HttpStatus::ok);
   CHECK(f.send("OPTIONS", "/identity_gate", "", {remote}, "x-http.psibase.io").status ==
         HttpStatus::unauthorized);
}
