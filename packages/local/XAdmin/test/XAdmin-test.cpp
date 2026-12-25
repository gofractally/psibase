// x-admin: the direct admin's passkey (gofractally/psibase#2395). A
// one-time password enrols it, a sign-in with it gives a cookie session,
// and the session is an admin's authority under the same-origin rule.
//
// The passkey is a P-256 key held by the test; authenticatorData and
// clientDataJSON are written by hand, as a browser and an authenticator
// would write them.
//
// An admin without a passkey is a secret key (gofractally/psibase#3019):
// the tests "x-admin key: ..." at the end. What the page makes from a key
// is made here by the test's own code, which is held to the one definition
// (rust/node/psinode-vault/admin-key-vectors.json) before it is used.
#include <services/local/XAdmin.hpp>

#include <catch2/catch_test_macros.hpp>
#include <psio/json_value.hpp>
#include <services/local/NodeVault.hpp>
#include "VaultBox.hpp"
#include "../src/HandoverProof.hpp"
#include <psibase/Actor.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/base64.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/tester.hpp>
#include <psibase/testerApi.hpp>
#include <services/local/XHttp.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/PrivateKeyInfo.hpp>
#include <services/system/Spki.hpp>

#include <algorithm>
#include <array>
#include <cctype>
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
   // For Fixture::send: this request is no browser's (it says nothing of
   // where it is from)
   const HttpHeader noBrowser{"X-Test-No-Browser", "1"};

   struct State
   {
      bool        enrolled;
      bool        armed;
      bool        keyAdmin;
      bool        signedIn;
      bool        authorized;
      std::string rpId;
      std::string rootHost;
      PSIO_REFLECT(State,
                   enrolled,
                   armed,
                   keyAdmin,
                   signedIn,
                   authorized,
                   rpId,
                   rootHost)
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

   // ---- The node's vault (rust/node/psinode/VAULT.md). The tester's
   // chains have the node's own vault behind the host function, so what
   // is asserted below is what the vault itself answered.

   const std::string theOneSentence = "this passkey cannot unlock the node's vault";

   std::string hex(std::string_view bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       out;
      for (unsigned char b : bytes)
      {
         out += digits[b >> 4];
         out += digits[b & 15];
      }
      return out;
   }
   std::string hex(std::span<const unsigned char> bytes)
   {
      return hex(std::string_view{reinterpret_cast<const char*>(bytes.data()), bytes.size()});
   }
   vaultbox::Bytes unhex(std::string_view text)
   {
      auto digit = [](char c) { return c <= '9' ? c - '0' : c - 'a' + 10; };
      vaultbox::Bytes out;
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         out.push_back(static_cast<unsigned char>(digit(text[i]) * 16 + digit(text[i + 1])));
      return out;
   }
   vaultbox::Bytes rawBytes(const std::string& base64url)
   {
      auto text = fromBase64Url(base64url);
      return {text.begin(), text.end()};
   }

   // A passkey's unlock secret: what the page makes of its PRF output
   using Secret = std::array<unsigned char, 32>;
   Secret secretOf(unsigned char prfByte)
   {
      std::array<unsigned char, 32> prf;
      prf.fill(prfByte);
      return vaultbox::unlockSecret(prf);
   }

   vaultbox::P256& p256()
   {
      static vaultbox::P256 curve;
      return curve;
   }

   struct VaultChallenge
   {
      std::string publicKey;
      std::string nonce;
      PSIO_REFLECT(VaultChallenge, publicKey, nonce)
   };
   struct VaultSignInChallenge
   {
      std::string                   challenge;
      std::optional<VaultChallenge> vault;
      PSIO_REFLECT(VaultSignInChallenge, challenge, vault)
   };
   struct TouchChallenge
   {
      std::string publicKey;
      std::string nonce;
      std::string rpId;
      std::string credentialId;
      PSIO_REFLECT(TouchChallenge, publicKey, nonce, rpId, credentialId)
   };
   struct VaultSignedIn
   {
      bool        signedIn = false;
      std::string vault;
      PSIO_REFLECT(VaultSignedIn, signedIn, vault)
   };
   struct Refusal
   {
      std::string error;
      PSIO_REFLECT(Refusal, error)
   };

   // The secret in a box to a challenge of the vault's, base64url
   std::string boxTo(const VaultChallenge& challenge, const Secret& secret)
   {
      return b64(vaultbox::sealToChallenge(p256(), secret, rawBytes(challenge.publicKey),
                                           rawBytes(challenge.nonce)));
   }

   // ---- An admin who is a secret key (gofractally/psibase#3019): the
   // page's half. The key is 32 bytes; the unlock secret is made from them
   // as from a passkey's answer, and the sign-in key under a label of its
   // own. The definition is rust/node/psinode-vault/admin-key-vectors.json,
   // which the first of the key's tests holds all of this to.

   const std::string keySignInLabel = "psibase node admin key sign-in v1";
   const std::string keyProofLabel  = "psibase node admin key proof v1";
   const std::string notTheKey      = "This is not the secret key of this node's admin";
   const std::string adminIsKey     = "This node's admin signs in with a secret key";
   const std::string adminIsPasskey = "This node's admin signs in with a passkey";

   std::string stringOf(std::span<const unsigned char> bytes)
   {
      return {reinterpret_cast<const char*>(bytes.data()), bytes.size()};
   }

   // PKCS8 PrivateKeyInfo of a P-256 private key, with its public point
   // (RFC 5958 around RFC 5915's ECPrivateKey)
   PrivateKeyInfo p256Key(std::span<const unsigned char, 32> scalar)
   {
      auto point = p256().publicOf(scalar);
      auto der =
          unhex("308187020100301306072a8648ce3d020106082a8648ce3d030107046d306b0201010420");
      der.insert(der.end(), scalar.begin(), scalar.end());
      auto tail = unhex("a144034200");
      der.insert(der.end(), tail.begin(), tail.end());
      der.insert(der.end(), point.begin(), point.end());
      return PrivateKeyInfo{.data = std::move(der)};
   }

   // What a proof signs: the label, the purpose, the admin host and the
   // challenge as text, each ended by a zero byte, then SHA-256 of the box
   std::string keyProofMessage(std::string_view purpose,
                               std::string_view host,
                               std::string_view challenge,
                               std::string_view box)
   {
      std::string message{keyProofLabel};
      message += '\0';
      message += purpose;
      message += '\0';
      message += host;
      message += '\0';
      message += challenge;
      message += '\0';
      auto hash = sha256(box.data(), box.size());
      message.append(reinterpret_cast<const char*>(hash.data()), hash.size());
      return message;
   }

   struct AdminKey
   {
      // The key: what the person keeps, and what never leaves their page
      std::array<unsigned char, 32> bytes;
      // What the vault is shown, in a box
      Secret unlock;
      // The sign-in key
      PrivateKeyInfo signer;
      // Its public half, DER SubjectPublicKeyInfo: what the node keeps
      std::string publicKey;
      // SHA-256 of that: the admin's identifier
      std::string identifier;

      explicit AdminKey(std::span<const unsigned char, 32> key)
      {
         std::copy(key.begin(), key.end(), bytes.begin());
         unlock    = vaultbox::unlockSecret(bytes);
         signer    = p256Key(vaultbox::deriveKey(bytes, keySignInLabel));
         auto spki = getSubjectPublicKeyInfo(signer);
         publicKey.assign(spki.data.begin(), spki.data.end());
         auto id = sha256(publicKey.data(), publicKey.size());
         identifier.assign(reinterpret_cast<const char*>(id.data()), id.size());
      }
      static AdminKey of(unsigned char byte)
      {
         std::array<unsigned char, 32> key;
         key.fill(byte);
         return AdminKey{key};
      }

      // The proof: r || s over the message, by the sign-in key
      std::string proof(std::string_view purpose,
                        std::string_view host,
                        std::string_view challenge,
                        std::string_view box) const
      {
         auto message = keyProofMessage(purpose, host, challenge, box);
         return stringOf(
             SystemService::AuthSig::sign(signer, sha256(message.data(), message.size())));
      }
   };

   // The admin's row as it was before an admin could be a secret key
   struct AdminRowBefore
   {
      std::vector<char> credentialId;
      std::vector<char> publicKey;
      std::int64_t      created = 0;
      PSIO_REFLECT(AdminRowBefore, credentialId, publicKey, created)
   };

   // What a key's `begin` answers
   struct KeyChallenge
   {
      std::string                   challenge;
      std::string                   rpId;
      std::optional<VaultChallenge> vault;
      PSIO_REFLECT(KeyChallenge, challenge, rpId, vault)
   };

   // A secret in a box to a challenge of the vault's: the bytes, whose hash
   // a key's proof signs
   std::string boxBytes(const VaultChallenge& challenge, const Secret& secret)
   {
      return stringOf(vaultbox::sealToChallenge(p256(), secret, rawBytes(challenge.publicKey),
                                             rawBytes(challenge.nonce)));
   }

   // ECDSA on P-256 of r || s over a digest, with the steps of x-admin's
   // own check (AdminLogin.cpp, `verify`): for the definition's signature
   bool verifiesP256(std::span<const unsigned char> point,
                     const Checksum256&             digest,
                     std::span<const unsigned char> rs)
   {
      const auto& c = *p256().curve;
      if (rs.size() != 64)
         return false;
      auto q = c.deserialize_point_uncompressed(point);
      auto r = c.deserialize_scalar(rs.first(32));
      auto s = c.deserialize_scalar(rs.last(32));
      if (!q || !r || !s)
         return false;
      auto m = c.scalar_from_wide_bytes(std::span<const std::uint8_t>{digest.data(), digest.size()});
      if (!m)
         return false;
      auto w     = c.scalar_invert_vartime(*s);
      auto u1    = c.scalar_mul(*m, w);
      auto u2    = c.scalar_mul(*r, w);
      auto table = c.mul2_setup_g(*q);
      return c.mul2_vartime_x_mod_order_eq(*table, *r, u1, u2);
   }

   // Whether a reply, its body or a header, holds `bytes` in a form a reply
   // could carry them in: as they are, in hex of either case, in base64url
   // or in base64. (The last character of a base64 form holds bits of
   // whatever follows the bytes, so it is not looked for.)
   bool tells(const HttpReply& reply, std::string_view bytes)
   {
      std::string all = text(reply);
      for (const auto& header : reply.headers)
      {
         all += '\n';
         all += header.name;
         all += ": ";
         all += header.value;
      }
      std::string upper = hex(bytes);
      std::ranges::transform(upper, upper.begin(),
                             [](unsigned char c) { return static_cast<char>(std::toupper(c)); });
      std::string url = b64(bytes);
      std::string std64 = toBase64(std::span<const char>{bytes.data(), bytes.size()});
      while (!std64.empty() && std64.back() == '=')
         std64.pop_back();
      url.pop_back();
      std64.pop_back();
      for (const std::string& form : {std::string{bytes}, hex(bytes), upper, url, std64})
         if (all.find(form) != std::string::npos)
            return true;
      return false;
   }

   // Whether a reply holds anything that is made from the key: the public
   // key as it is kept, its point, either coordinate, or the identifier
   bool tellsOf(const HttpReply& reply, const AdminKey& key)
   {
      const auto& spki = key.publicKey;
      for (const std::string& part : {spki, spki.substr(26), spki.substr(27, 32),
                                      spki.substr(59, 32), key.identifier})
         if (tells(reply, part))
            return true;
      return false;
   }

   // The one definition (rust/node/psinode-vault, test `admin_key_vectors`),
   // which the build puts beside the test (CMakeLists.txt)
   psio::json_value adminKeyVectors()
   {
      auto file = readWholeFile("admin-key-vectors.json");
      REQUIRE(!file.empty());
      return psio::from_ijson<psio::json_value>(std::string{file.begin(), file.end()});
   }

   const std::string& vectorText(const psio::json_value& v, std::string_view name)
   {
      const auto* member = v.find(name);
      REQUIRE(member);
      REQUIRE(member->as_string());
      return *member->as_string();
   }

   // GET /vault, as x-admin answers it
   struct VaultView
   {
      psio::json_value json;
      std::string      word(std::string_view name) const
      {
         auto* v = json.find(name);
         return v && v->as_string() ? *v->as_string() : std::string{};
      }
      std::string state() const { return word("state"); }
      // "sealed", "waiting" or "" for a passkey the vault does not list
      std::string admin(std::string_view credential) const
      {
         auto* list = json.find("admins");
         REQUIRE(list);
         REQUIRE(list->as_array());
         for (const auto& entry : *list->as_array())
            if (*entry.find("credential")->as_string() == hex(credential))
            {
               CHECK(*entry.find("name")->as_string() == "admin");
               return *entry.find("sealed")->as_bool() ? "sealed" : "waiting";
            }
         return {};
      }
      std::size_t admins() const { return json.find("admins")->as_array()->size(); }
      // The session's own passkey: its id in hex and how it stands; empty
      // for a session that is no passkey's
      std::pair<std::string, std::string> mine() const
      {
         auto* v = json.find("thisCredential");
         REQUIRE(v);
         if (v->is_null())
            return {};
         return {*v->find("id")->as_string(), *v->find("status")->as_string()};
      }
      bool canUnlock() const { return *json.find("canUnlock")->as_bool(); }
      std::string why() const { return word("why"); }
   };

   struct IssuedToken
   {
      std::string   token;
      std::uint32_t expires;
      PSIO_REFLECT(IssuedToken, token, expires)
   };
   // GET /boot
   struct BootSaid
   {
      bool          chain    = false;
      bool          finished = false;
      std::uint32_t left     = 0;
      PSIO_REFLECT(BootSaid, chain, finished, left)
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

   std::string cookieOf(const HttpReply& reply);
   HttpHeader  cookie(const std::string& value);

   struct Fixture
   {
      std::unique_ptr<TestChain> owned;
      TestChain&                 t;
      Passkey                    passkey;

      // A TEST NODE's chain unless `production` is asked for: its vault is
      // unlocked as --insecure-test-mode unlocks one, so the tester's
      // connection (the node's socket) is an admin's by itself, which the
      // tests use to set things up. `production`: a node nobody signed in
      // to: no vault until a passkey makes one, and nothing is an admin's
      // but a session.
      enum Kind { testNode, production };
      explicit Fixture(Kind kind = testNode) : owned(new TestChain), t(*owned)
      {
         if (kind == testNode)
            t.unlockVault();
      }
      explicit Fixture(TestChain& chain) : t(chain) {}

      // The environment alone, as it would have been when the node started
      void setPassword(const std::string& enrollPassword)
      {
         setEnv("PSIBASE_ADMIN_ENROLL_PASSWORD", enrollPassword);
      }
      // The node's own configuration names the account it produces as
      // (what GET /config says as `producer`); an empty name: none
      void setProducer(const std::string& name)
      {
         HostConfigRow config{
             "psitest", std::format(R"({{"host":{{"hosts":["psibase.io"]{}}}}})",
                                    name.empty() ? "" : std::format(R"(,"producer":"{}")", name))};
         tester::raw::checkoutSubjective(t.nativeHandle());
         t.kvPut(config.db, config.key(), config);
         check(tester::raw::commitSubjective(t.nativeHandle()), "Failed to commit changes");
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

      // A request with the admin's cookie is the admin page's own, as a
      // browser marks one (`Sec-Fetch-Site: same-origin`), unless the test
      // says where it is from itself (an Origin, a Sec-Fetch-Site) or that
      // it is no browser's at all (`noBrowser`, which is taken off).
      HttpReply send(std::string             method,
                     std::string             target,
                     std::string             body    = "",
                     std::vector<HttpHeader> headers = {},
                     std::string             host    = adminHost)
      {
         auto has = [&](std::string_view name)
         { return std::ranges::any_of(headers, [&](const auto& h) { return h.matches(name); }); };
         bool bare = has(noBrowser.name);
         std::erase_if(headers, [](const auto& h) { return h.matches(noBrowser.name); });
         if (!bare && host == adminHost && !has("origin") && !has("sec-fetch-site") &&
             std::ranges::any_of(headers, [](const auto& h)
                                 { return h.matches("cookie") && h.value.starts_with("__Host-ADMIN="); }))
            headers.push_back({"Sec-Fetch-Site", "same-origin"});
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

      // ---- the node's vault

      VaultSignInChallenge vaultBegin()
      {
         return as<VaultSignInChallenge>(post("/admin-login/begin", "{}"));
      }

      // The finish of a sign-in with the fixture's passkey: `box` is sent
      // as it is given (base64url), or not at all
      HttpReply vaultFinish(const std::string& challenge, const std::optional<std::string>& box)
      {
         auto client = clientData("webauthn.get", challenge, ownOrigin);
         auto auth   = authData(adminHost, 0x05);
         return post("/admin-login/finish",
                     std::format(R"({{"challenge":"{}","credentialId":"{}","clientDataJSON":"{}",)"
                                 R"("authenticatorData":"{}","signature":"{}"{}}})",
                                 challenge, b64(passkey.id), b64(client), b64(auth),
                                 b64(passkey.sign(auth, client)),
                                 box ? std::format(R"(,"box":"{}")", *box) : std::string{}));
      }

      // A sign-in whose passkey gave the page this secret (or none): what
      // the vault said, and the session's cookie
      std::pair<std::string, std::string> vaultSignIn(const std::optional<Secret>& secret)
      {
         auto begin = vaultBegin();
         REQUIRE(begin.vault.has_value());
         std::optional<std::string> box;
         if (secret)
            box = boxTo(*begin.vault, *secret);
         auto reply = vaultFinish(begin.challenge, box);
         auto said  = as<VaultSignedIn>(reply);
         CHECK(said.signedIn);
         auto session = cookieOf(reply);
         CHECK(session.size() == 43);
         return {said.vault, session};
      }

      VaultView vault(std::vector<HttpHeader> headers)
      {
         auto reply = send("GET", "/vault", "", std::move(headers));
         INFO(text(reply));
         REQUIRE(reply.status == HttpStatus::ok);
         return {psio::from_ijson<psio::json_value>(text(reply))};
      }

      // A fresh touch of a passkey whose session is `session`: the body's
      // "touch" member
      std::string touch(const std::string& session, const Secret& secret)
      {
         auto challenge = as<TouchChallenge>(post("/vault/challenge", "", {remote, cookie(session)}));
         CHECK(challenge.rpId == adminHost);
         return std::format(R"({{"nonce":"{}","box":"{}"}})", challenge.nonce,
                            boxTo({challenge.publicKey, challenge.nonce}, secret));
      }

      // POST /vault/approve or /vault/remove-admin by `session`, naming `other`
      HttpReply change(const std::string& what,
                       const std::string& session,
                       std::string_view   other,
                       const std::string& touchJson)
      {
         return post("/vault/" + what,
                     std::format(R"({{"credential":"{}","touch":{}}})", hex(other), touchJson),
                     {remote, cookie(session)});
      }

      // The node's one admin passkey becomes this one, as an enrolment
      // after --admin-reset-passkey would make it, but with the sessions
      // kept: x-admin enrols one passkey, and this is how a test has two.
      void enrolled(const Passkey& key)
      {
         AdminPasskeyRow row{.credentialId = std::vector<char>(key.id.begin(), key.id.end()),
                             .publicKey = std::vector<char>(key.pub.data.begin(), key.pub.data.end()),
                             .created   = 1};
         tester::raw::checkoutSubjective(t.nativeHandle());
         XAdmin{}.open<AdminPasskeyTable>().put(row);
         check(tester::raw::commitSubjective(t.nativeHandle()), "Failed to commit changes");
         passkey = key;
      }

      // ---- an admin who is a secret key

      HttpReply keyEnrollBegin(const std::string& pw = password)
      {
         return post("/admin-login/key/enroll/begin", std::format(R"({{"password":"{}"}})", pw));
      }

      // `box`: the bytes, sent in base64url, or no box at all
      HttpReply keyEnrollFinish(const std::string&                challenge,
                                std::string_view                  publicKey,
                                std::string_view                  signature,
                                const std::optional<std::string>& box)
      {
         return post("/admin-login/key/enroll/finish",
                     std::format(R"({{"challenge":"{}","publicKey":"{}","signature":"{}"{}}})",
                                 challenge, b64(publicKey), b64(signature),
                                 box ? std::format(R"(,"box":"{}")", b64(*box)) : std::string{}));
      }

      // Sets the node's admin up as `key`, behind the one-time password,
      // as the page does: the reply
      HttpReply keyEnroll(const AdminKey& key, const std::string& pw = password)
      {
         auto begin = as<KeyChallenge>(keyEnrollBegin(pw));
         REQUIRE(begin.vault.has_value());
         auto box = boxBytes(*begin.vault, key.unlock);
         return keyEnrollFinish(begin.challenge, key.publicKey,
                                key.proof("enroll", adminHost, begin.challenge, box), box);
      }

      KeyChallenge keyBegin() { return as<KeyChallenge>(post("/admin-login/key/begin", "{}")); }

      HttpReply keyFinish(const std::string&                challenge,
                          std::string_view                  signature,
                          const std::optional<std::string>& box)
      {
         return post("/admin-login/key/finish",
                     std::format(R"({{"challenge":"{}","signature":"{}"{}}})", challenge,
                                 b64(signature),
                                 box ? std::format(R"(,"box":"{}")", b64(*box)) : std::string{}));
      }

      // A sign-in with `key`, as the page does it: the reply
      HttpReply keySignIn(const AdminKey& key)
      {
         auto begin = keyBegin();
         REQUIRE(begin.vault.has_value());
         auto box = boxBytes(*begin.vault, key.unlock);
         return keyFinish(begin.challenge, key.proof("sign-in", adminHost, begin.challenge, box),
                          box);
      }

      // The node's one admin becomes this secret key, with the sessions
      // kept (as `enrolled` for a passkey)
      void enrolledKey(const AdminKey& key)
      {
         AdminPasskeyRow row{
             .credentialId = std::vector<char>(key.identifier.begin(), key.identifier.end()),
             .publicKey    = std::vector<char>(key.publicKey.begin(), key.publicKey.end()),
             .created      = 1,
             .kind         = AdminPasskeyRow::key};
         tester::raw::checkoutSubjective(t.nativeHandle());
         XAdmin{}.open<AdminPasskeyTable>().put(row);
         check(tester::raw::commitSubjective(t.nativeHandle()), "Failed to commit changes");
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
   CHECK(f.send("POST", "/admin_accounts", grant, {remote, cookie(session), noBrowser}).status ==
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
   CHECK(f.send("GET", "/config", "", {remote, cookie(session), {"Upgrade", "websocket"}, noBrowser})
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
   // (More sign-ins are begun in this test than are in the life of one
   // challenge: the node is started again here and below, which forgets
   // the challenges of the run before and nothing else.)
   f.start(password);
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

   f.start(password);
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

   // At most 16 challenges are issued in the life of one: a begin beyond
   // that is refused, and the ones before it stand
   {
      // (A start of the node forgets the challenges of the run before.)
      f.start(password);
      auto first = f.signInChallenge();
      for (int i = 0; i < 15; ++i)
         f.signInChallenge();
      CHECK(challengeCount() == 16);
      for (int i = 0; i < 5; ++i)
      {
         auto reply = f.post("/admin-login/begin", "{}");
         CHECK(reply.status == HttpStatus::tooManyRequests);
         CHECK(hasHeader(reply, "retry-after"));
      }
      CHECK(challengeCount() == 16);
      // (The fault: the first one pushed out by those after it.)
      auto reply = f.signInFinish(first, get(first), auth, f.passkey.sign(auth, get(first)));
      INFO(text(reply));
      CHECK(reply.status == HttpStatus::ok);
      // A challenge that was used still counts until it expires
      CHECK(challengeCount() == 16);
      CHECK(f.post("/admin-login/begin", "{}").status == HttpStatus::tooManyRequests);
   }
   // At most 16 sessions: the oldest gives way
   {
      f.start(password);
      auto oldest = cookieOf(f.signIn());
      REQUIRE(oldest.size() == 43);
      CHECK(f.state({cookie(oldest)}).signedIn);
      std::string newest;
      for (int i = 0; i < 16; ++i)
      {
         // (Seventeen sign-ins are more than are begun in the life of one
         // challenge: the node is started again part-way, which keeps the
         // sessions.)
         if (i == 8)
            f.start(password);
         newest = cookieOf(f.signIn());
      }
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
   CHECK(f.send("POST", "/admin_accounts", grant, {remote, bearer, cookie(session), noBrowser}).status ==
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
   auto standing = as<ChainLogin>(f.send("POST", "/admin_login"));
   CHECK(standing.token_type == "bearer");
   CHECK(!standing.expires.has_value());
   CHECK(stats(standing.access_token));
   CHECK(f.send("POST", "/admin_login", "", {remote}).status == HttpStatus::unauthorized);

   // For an admin session: ten minutes at most
   auto now   = nowSeconds();
   auto first = as<ChainLogin>(f.send("POST", "/admin_login", "", {remote, cookie(session)}));
   REQUIRE(first.expires.has_value());
   CHECK(*first.expires > now + 590);
   CHECK(*first.expires <= now + 601);
   CHECK(stats(first.access_token));
   auto second = as<ChainLogin>(f.send("POST", "/admin_login", "", {remote, cookie(session)}));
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
   CHECK(f.send("POST", "/admin_login", "", {remote, cookie(session)}).status ==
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

   // A plain read with the cookie is the admin page's own, or is refused
   CHECK(f.send("GET", "/config", "", {remote, byCookie, {"Sec-Fetch-Site", "same-origin"}})
             .status == HttpStatus::ok);
   {
      auto reply =
          f.send("GET", "/config", "", {remote, byCookie, {"Origin", "https://evil.psibase.io"}});
      CHECK(reply.status == HttpStatus::forbidden);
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
   CHECK(f.send("GET", "/peers", "", {remote, byCookie, {"Origin", ownOrigin}}, "x-peers.psibase.io").status ==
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

TEST_CASE("x-admin: where a request comes from makes it an admin's only on a test node's socket")
{
   // The tester's connection is the node's UNIX socket; a request with
   // X-Forwarded-For is one a proxy passed on. (What a TCP connection
   // gets is tested against a real node: test_admin_login.py.)
   const HttpHeader named{"X-Remote-User", "somebody"};
   // "admin:correct horse battery", as HTTP Basic sends it
   const HttpHeader basic{"Authorization", "Basic YWRtaW46Y29ycmVjdCBob3JzZSBiYXR0ZXJ5"};
   const HttpHeader loopback{"X-Forwarded-For", "127.0.0.1"};

   auto refusedEverywhere = [&](Fixture& f)
   {
      // The fault each line catches is the way in it names coming back.
      // The socket by itself (the rule before: always an admin)
      CHECK(f.send("GET", "/config").status == HttpStatus::unauthorized);
      CHECK(!f.state().authorized);
      // A password sent with the request
      CHECK(f.send("GET", "/config", "", {basic}).status == HttpStatus::unauthorized);
      CHECK(f.send("GET", "/config", "", {remote, basic}).status == HttpStatus::unauthorized);
      // A trusted address: the one the request was forwarded for is in
      // PSIBASE_ADMIN_IP, or is loopback
      CHECK(f.send("GET", "/config", "", {remote}).status == HttpStatus::unauthorized);
      CHECK(f.send("GET", "/config", "", {loopback}).status == HttpStatus::unauthorized);
      // The header by which a trusted proxy named a user
      CHECK(f.send("GET", "/config", "", {named}).status == HttpStatus::unauthorized);
      CHECK(f.send("GET", "/config", "", {remote, named}).status == HttpStatus::unauthorized);
      // The node's other local services ask x-admin the same question
      CHECK(f.send("GET", "/peers", "", {}, "x-peers.psibase.io").status ==
            HttpStatus::unauthorized);
      CHECK(f.send("GET", "/peers", "", {basic}, "x-peers.psibase.io").status ==
            HttpStatus::unauthorized);
   };

   SECTION("a node with no vault: nothing but a session")
   {
      Fixture f{Fixture::production};
      f.setEnv("PSIBASE_ADMIN_IP", "203.0.113.0/24,127.0.0.0/8");
      f.setEnv("PSIBASE_USERNAME_FIELD", "X-Remote-User");
      // (The tester's chain has started its session: the node's own
      // load, before that, is past.)
      refusedEverywhere(f);
      f.start("");
      refusedEverywhere(f);
      f.start(password);
      refusedEverywhere(f);
   }

   SECTION("a node whose vault a passkey unlocked: nothing but a session")
   {
      // (The fault: any vault that is unlocked taken for a test node's.)
      Fixture f{Fixture::production};
      f.setEnv("PSIBASE_ADMIN_IP", "203.0.113.0/24,127.0.0.0/8");
      f.setEnv("PSIBASE_USERNAME_FIELD", "X-Remote-User");
      f.start(password);
      REQUIRE(f.enroll().status == HttpStatus::ok);
      auto [made, session] = f.vaultSignIn(secretOf(0x71));
      REQUIRE(made == "made");
      REQUIRE(f.vault({remote, cookie(session)}).state() == "unlocked");
      refusedEverywhere(f);
      // The session is the way in, from the socket and from elsewhere
      CHECK(f.send("GET", "/config", "", {cookie(session)}).status == HttpStatus::ok);
      CHECK(f.send("GET", "/config", "", {remote, cookie(session)}).status == HttpStatus::ok);
   }

   SECTION("a test node: its socket, and only while its vault is unlocked")
   {
      Fixture f;
      f.start("");
      // (The fault: the socket an admin on no node at all, which would
      // leave every test and script without a way to set a node up.)
      CHECK(f.send("GET", "/config").status == HttpStatus::ok);
      CHECK(f.state().authorized);
      CHECK(f.send("GET", "/peers", "", {}, "x-peers.psibase.io").status == HttpStatus::ok);
      // What a proxy passed on is not the socket's own, whatever address
      // it names, and a proxy's header names nobody
      f.setEnv("PSIBASE_ADMIN_IP", "203.0.113.0/24,127.0.0.0/8");
      f.setEnv("PSIBASE_USERNAME_FIELD", "X-Remote-User");
      CHECK(f.send("GET", "/config", "", {remote}).status == HttpStatus::unauthorized);
      CHECK(f.send("GET", "/config", "", {loopback}).status == HttpStatus::unauthorized);
      CHECK(f.send("GET", "/config", "", {remote, named}).status == HttpStatus::unauthorized);
      CHECK(f.send("GET", "/config", "", {remote, basic}).status == HttpStatus::unauthorized);
      // Locked, the vault no longer says it is a test node's
      tester::raw::testerVault(f.t.nativeHandle(), 2);
      CHECK(f.send("GET", "/config").status == HttpStatus::unauthorized);
      tester::raw::testerVault(f.t.nativeHandle(), 1);
      CHECK(f.send("GET", "/config").status == HttpStatus::ok);
   }
}

TEST_CASE("x-admin login: a node that listens on TCP starts only with a passkey or the means to enrol one")
{
   Fixture           f{Fixture::production};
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
   // On a UNIX socket alone it is the same: the socket is nobody's way in,
   // so such a node would have no admin and no way to make one. (The
   // fault: a node behind a proxy that comes up with nobody able to enrol
   // and no word of what to do.) With no listener at all (the tester's
   // own chain) nobody reaches it, and it starts.
   refused(f.startListening("", local), "PSIBASE_ADMIN_ENROLL_PASSWORD is not set");
   refused(f.startListening("fifteen chars..", local), "is too short");
   CHECK(!f.startListening("", "[]").has_value());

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
      refused(f.startListening(password, local), "was already used");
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

   // A VAULT THAT A PASSKEY UNLOCKED IS NOT A DEVELOPMENT NODE'S. Only a
   // vault whose state says `development` (the node was started with
   // --insecure-test-mode, which the node itself refuses on any listener
   // beyond this machine and on any public host name) lets a node with a
   // TCP listener start with neither a passkey nor a password; the node's
   // own test holds that case (programs/psinode/tests/test_admin_login.py,
   // test_start_in_insecure_test_mode). Here the vault is made and
   // unlocked by the passkey, the passkey's row is taken out, and the start
   // is refused as ever. (The faults: the check skipped always; skipped
   // for any vault that is unlocked.)
   {
      REQUIRE(f.enroll().status == HttpStatus::ok);
      auto [made, session] = f.vaultSignIn(secretOf(0x71));
      REQUIRE(made == "made");
      auto view = f.vault({remote, cookie(session)});
      REQUIRE(view.state() == "unlocked");
      auto table = XAdmin{}.open<AdminPasskeyTable>();
      auto row   = table.get({});
      REQUIRE(row.has_value());
      table.remove(*row);
      refused(f.startListening("", http), "PSIBASE_ADMIN_ENROLL_PASSWORD is not set");
      refused(f.startListening("", https), "PSIBASE_ADMIN_ENROLL_PASSWORD is not set");
   }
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

TEST_CASE("x-admin login: whether visitors must sign in is set by the admin page and nobody else")
{
   // x-http's /identity_gate, as the admin page's switch uses it
   // (ui/src/lib/visitor-gate.ts), on a node that is not a test node: no
   // connection is an admin's by itself.
   Fixture f{Fixture::production};
   f.start(password);
   REQUIRE(f.enroll().status == HttpStatus::ok);
   auto [made, session] = f.vaultSignIn(secretOf(0x41));
   REQUIRE(made == "made");
   auto tok = f.token({remote, cookie(session)});
   REQUIRE(tok.size() == 43);

   const std::string host = "x-http.psibase.io";
   const std::string on   = R"({"required":true})";
   const std::string off  = R"({"required":false})";
   auto              page = [&](std::string origin = ownOrigin) -> std::vector<HttpHeader>
   { return {remote, {"Origin", std::move(origin)}, {"Authorization", "Bearer padm." + tok}}; };
   auto required = [&]
   {
      auto reply = f.send("GET", "/identity_gate", "", page(), host);
      REQUIRE(reply.status == HttpStatus::ok);
      return std::string{reply.body.begin(), reply.body.end()};
   };

   CHECK(required() == off);
   // (The fault: a change that is answered 200 and not kept.)
   CHECK(f.send("PUT", "/identity_gate", on, page(), host).status == HttpStatus::ok);
   CHECK(required() == on);

   // NOBODY ELSE TURNS IT OFF. The faults, in order: a connection that is an
   // admin's by itself on such a node; the admin's cookie taken on a host
   // that is not the admin's; a token taken from whatever page presents it
   // (an app's page that got hold of one would open the network to
   // everybody); a token taken from a caller that names no page at all.
   CHECK(f.send("PUT", "/identity_gate", off, {}, host).status == HttpStatus::unauthorized);
   CHECK(f.send("PUT", "/identity_gate", off, {remote}, host).status == HttpStatus::unauthorized);
   CHECK(f.send("PUT", "/identity_gate", off, {remote, cookie(session), {"Origin", ownOrigin}}, host)
             .status == HttpStatus::unauthorized);
   for (std::string origin :
        {"https://tokens.psibase.io", "https://x-http.psibase.io", "https://psibase.io",
         "https://x-admin.psibase.io.evil.example", "http://x-admin.psibase.io"})
   {
      INFO(origin);
      CHECK(f.send("PUT", "/identity_gate", off, page(origin), host).status ==
            HttpStatus::unauthorized);
   }
   CHECK(f.send("PUT", "/identity_gate", off, {remote, {"Authorization", "Bearer padm." + tok}}, host)
             .status == HttpStatus::unauthorized);
   CHECK(f.send("GET", "/identity_gate", "", {remote}, host).status == HttpStatus::unauthorized);
   CHECK(required() == on);

   // The admin page turns it off again
   CHECK(f.send("PUT", "/identity_gate", off, page(), host).status == HttpStatus::ok);
   CHECK(required() == off);

   // Signed out, the token the page held is nothing
   CHECK(f.post("/admin-login/out", "", {cookie(session)}).status == HttpStatus::noContent);
   CHECK(f.send("PUT", "/identity_gate", on, page(), host).status == HttpStatus::unauthorized);
}

TEST_CASE("x-http: with nothing set visitors must sign in, except on a test node; what an admin sets is what counts on both")
{
   // The gate's readers (packages/local/XHttp/src/XHttp.cpp, identityGate):
   // the request path, which is what refuses a visitor here, and the
   // admin's route, which says what the node goes by. (The fault: a reader
   // with a default of its own, so that the route says one thing and the
   // node does another, or a node that no admin has touched is open.)
   const std::string host = "x-http.psibase.io";
   const std::string on   = R"({"required":true})";
   const std::string off  = R"({"required":false})";
   const std::string https = R"([{"protocol":"https","address":"127.0.0.1","port":8443}])";
   // Somebody signed in to nothing asks an app of the chain a question
   auto visitor = [](Fixture& f)
   {
      const std::string query = R"({ getAccount(accountName: "accounts") { accountNum } })";
      auto reply = f.t.http(HttpRequest{.host        = "accounts.psibase.io",
                                        .method      = "POST",
                                        .target      = "/graphql",
                                        .contentType = "application/graphql",
                                        .headers     = {remote},
                                        .body        = std::vector<char>(query.begin(), query.end())});
      return std::pair{reply.status, std::string{reply.body.begin(), reply.body.end()}};
   };
   auto served = [&](Fixture& f)
   {
      auto [status, body] = visitor(f);
      INFO(body);
      if (status == HttpStatus::ok)
         return true;
      // Refused by the gate and by nothing else
      CHECK(status == HttpStatus::unauthorized);
      CHECK(body == R"({"error":"sign-in required"})");
      return false;
   };

   SECTION("a node that is not a test node")
   {
      // No vault but a passkey's, and a listener: a node people reach
      DefaultTestChain chain{DefaultTestChain::defaultPackages(), false, {}, true, false};
      Fixture          f(chain);
      REQUIRE(!f.startListening(password, https).has_value());
      std::string tok;
      auto        page = [&]() -> std::vector<HttpHeader>
      { return {remote, {"Origin", ownOrigin}, {"Authorization", "Bearer padm." + tok}}; };
      auto said = [&]
      {
         auto reply = f.send("GET", "/identity_gate", "", page(), host);
         REQUIRE(reply.status == HttpStatus::ok);
         return std::string{reply.body.begin(), reply.body.end()};
      };
      // BEFORE ITS VAULT IS MADE OR UNLOCKED, and after: the node's kind is
      // recorded when its session starts, when such a node's vault says
      // nothing of development. (The fault: that "nothing said yet" read
      // as "a test node", so that the node is open until, or after, the
      // passkey unlocks it.)
      auto enrolled = cookieOf(f.enroll());
      REQUIRE(enrolled.size() == 43);
      tok = f.token({remote, cookie(enrolled)});
      CHECK(said() == on);
      CHECK(!served(f));
      auto [made, session] = f.vaultSignIn(secretOf(0x41));
      REQUIRE(made == "made");
      tok = f.token({remote, cookie(session)});
      // No admin has set anything
      CHECK(said() == on);
      CHECK(!served(f));
      // The admin's word, either way, is what counts from then on
      CHECK(f.send("PUT", "/identity_gate", off, page(), host).status == HttpStatus::ok);
      CHECK(said() == off);
      CHECK(served(f));
      CHECK(f.send("PUT", "/identity_gate", on, page(), host).status == HttpStatus::ok);
      CHECK(said() == on);
      CHECK(!served(f));
   }
   SECTION("a chain in the tester, which listens to nobody, is not gated whichever vault it has")
   {
      // (The fault: every chain test that reads as a visitor refused.)
      DefaultTestChain chain{DefaultTestChain::defaultPackages(), false, {}, true, false};
      Fixture          f(chain);
      CHECK(served(f));
   }
   SECTION("a test node")
   {
      // Its vault unlocked as --insecure-test-mode unlocks one, and a listener
      DefaultTestChain chain;
      Fixture          f(chain);
      REQUIRE(!f.startListening(password, https).has_value());
      auto said = [&]
      {
         auto reply = f.send("GET", "/identity_gate", "", {}, host);
         REQUIRE(reply.status == HttpStatus::ok);
         return std::string{reply.body.begin(), reply.body.end()};
      };
      CHECK(said() == off);
      CHECK(served(f));
      CHECK(f.send("PUT", "/identity_gate", on, {}, host).status == HttpStatus::ok);
      CHECK(said() == on);
      CHECK(!served(f));
      CHECK(f.send("PUT", "/identity_gate", off, {}, host).status == HttpStatus::ok);
      CHECK(said() == off);
      CHECK(served(f));
   }
}

TEST_CASE("x-signup: on a node with no chain a visitor is sent to the admin page, as from every other address")
{
   Fixture f;
   f.start(password);
   auto location = [](const HttpReply& reply) -> std::string
   {
      for (const auto& h : reply.headers)
         if (h.matches("location"))
            return h.value;
      return {};
   };
   // An address with no service of the node's own behind it
   auto other = f.send("GET", "/", "", {remote}, "tokens.psibase.io");
   REQUIRE(other.status == HttpStatus::found);
   REQUIRE(location(other).ends_with("://x-admin.psibase.io/"));
   // (The fault: the sign-up page, or its answer that sign-up is closed,
   // given at a node that has no network to sign up to.)
   for (std::string target : {"/", "/status", "/ready", "/list/x"})
   {
      INFO(target);
      auto reply = f.send("GET", target, "", {remote}, "x-signup.psibase.io");
      CHECK(reply.status == other.status);
      CHECK(location(reply) == location(other));
   }
   CHECK(f.send("POST", "/begin", R"({"provider":"dev"})", {remote}, "x-signup.psibase.io").status ==
         HttpStatus::serviceUnavailable);
   // What is the admin's is answered as before: the admin page sets the
   // service up before there is a chain.
   CHECK(f.send("GET", "/config", "", {}, "x-signup.psibase.io").status == HttpStatus::ok);
   CHECK(f.send("GET", "/config", "", {remote}, "x-signup.psibase.io").status ==
         HttpStatus::unauthorized);
}

TEST_CASE("x-admin login: the admin's cookie counts only on a request of the admin page's own")
{
   // What a browser says of where a request came from: Sec-Fetch-Site, and
   // an Origin on some requests. The admin's cookie is sent by the browser
   // with what a page of ANY host of this network asks of the admin host
   // (they are one site to it).
   DefaultTestChain chain{DefaultTestChain::defaultPackages(), false, {}, true, false};
   Fixture          f(chain);
   f.setPassword(password);
   REQUIRE(cookieOf(f.enroll()).size() == 43);
   auto [made, session] = f.vaultSignIn(secretOf(0x41));
   REQUIRE(made == "made");
   const HttpHeader mine = cookie(session);
   using Headers         = std::vector<HttpHeader>;

   struct From
   {
      std::string site;
      std::string origin;
   };
   // (The fault: the cookie honoured for a request that another host's
   // page caused: a plain GET was taken from anywhere, and GET /admin_login
   // made and recorded a chain token for it.)
   for (std::string target :
        {"/config", "/native/admin/keys", "/admin_login", "/vault", "/admin_accounts"})
      for (const auto& from : {From{"same-site", "https://x-ipfs.psibase.io"},
                               From{"same-site", ""},
                               From{"cross-site", "https://elsewhere.example"},
                               From{"same-origin", "https://x-ipfs.psibase.io"}})
      {
         INFO(target << " from " << from.site << " " << from.origin);
         Headers headers{remote, mine, {"Sec-Fetch-Site", from.site}};
         if (!from.origin.empty())
            headers.push_back({"Origin", from.origin});
         auto reply = f.send("GET", target, "", headers);
         CHECK(reply.status == HttpStatus::unauthorized);
         CHECK(text(reply).find("access_token") == std::string::npos);
      }
   // An address typed, or a bookmark: no page asked. It opens a page, and
   // is nobody's request for what only an admin reads.
   CHECK(f.send("GET", "/config", "",
                {remote, mine, {"Sec-Fetch-Site", "none"}, {"Sec-Fetch-Mode", "navigate"},
                 {"Sec-Fetch-Dest", "document"}})
             .status == HttpStatus::unauthorized);
   // A caller that says nothing of where it is from (no browser): the
   // cookie alone is nothing; with the admin host's own origin it counts.
   CHECK(f.send("GET", "/config", "", {remote, mine, noBrowser}).status ==
         HttpStatus::unauthorized);
   CHECK(f.send("GET", "/config", "", {remote, mine, {"Origin", ownOrigin}}).status ==
         HttpStatus::ok);

   // The admin page's own requests are served
   const Headers own{remote, mine, {"Sec-Fetch-Site", "same-origin"}};
   CHECK(f.send("GET", "/config", "", own).status == HttpStatus::ok);
   CHECK(f.send("GET", "/vault", "", own).status == HttpStatus::ok);
   CHECK(f.send("GET", "/native/admin/keys", "", own).status != HttpStatus::unauthorized);

   // THE CHAIN TOKEN IS ASKED FOR BY A POST: making and recording one is
   // not what a GET does, whoever sends it.
   CHECK(f.send("GET", "/admin_login", "", own).status == HttpStatus::methodNotAllowed);
   auto issued = f.send("POST", "/admin_login", "",
                        {remote, mine, {"Sec-Fetch-Site", "same-origin"}, {"Origin", ownOrigin}});
   REQUIRE(issued.status == HttpStatus::ok);
   CHECK(as<ChainLogin>(issued).expires.has_value());
   CHECK(f.send("POST", "/admin_login", "",
                {remote, mine, {"Sec-Fetch-Site", "same-site"},
                 {"Origin", "https://x-ipfs.psibase.io"}})
             .status == HttpStatus::unauthorized);
}

TEST_CASE("x-admin login: a sign-in that was begun is finished, however many others begin after it")
{
   Fixture f{Fixture::production};
   f.start(password);
   REQUIRE(f.enroll().status == HttpStatus::ok);
   const auto secret = secretOf(0x41);
   {
      auto [made, session] = f.vaultSignIn(secret);
      REQUIRE(made == "made");
   }
   // The admin begins a sign-in, and has not touched the passkey yet
   auto mine = f.vaultBegin();
   REQUIRE(mine.vault.has_value());

   // SOMEBODY ELSE BEGINS A HUNDRED, and spends each one it is given at
   // once, so that none of its own is left waiting. Beginning needs no
   // authority: an Origin, which a program writes as it likes.
   int given = 0, refused = 0;
   for (int i = 0; i < 100; ++i)
   {
      auto reply = f.post("/admin-login/begin", "{}", {remote});
      if (reply.status == HttpStatus::ok)
      {
         ++given;
         auto theirs = as<VaultSignInChallenge>(reply).challenge;
         f.post("/admin-login/finish",
                std::format(R"({{"challenge":"{}","credentialId":"AA","clientDataJSON":"AA",)"
                            R"("authenticatorData":"AA","signature":"AA"}})",
                            theirs),
                {remote});
      }
      else
      {
         ++refused;
         // Told to come back, and when
         CHECK(reply.status == HttpStatus::tooManyRequests);
         CHECK(hasHeader(reply, "retry-after"));
      }
   }
   INFO("of the 100: " << given << " given a challenge, " << refused << " refused");
   // (The fault: the admin's own sign-in pushed out by others' begins, in
   // x-admin's record or in the vault's, which keeps sixteen: the admin
   // touches the passkey and is told the challenge has expired.)
   auto reply = f.vaultFinish(mine.challenge, boxTo(*mine.vault, secret));
   INFO(text(reply));
   REQUIRE(reply.status == HttpStatus::ok);
   auto said = as<VaultSignedIn>(reply);
   CHECK(said.signedIn);
   CHECK(said.vault == "unlocked");
   CHECK(cookieOf(reply).size() == 43);
   // Fewer were given than the vault keeps, so none of them pushed it out
   CHECK(given < 16);
}

TEST_CASE("x-http: x-admin's own server is not taken away or pointed elsewhere")
{
   // What is under /native/ on the admin host is answered by the node
   // itself once x-admin has been asked and has let the request through.
   // x-admin is asked because it is the server of its own host.
   Fixture f{Fixture::production};
   f.start(password);
   REQUIRE(f.enroll().status == HttpStatus::ok);
   auto [made, session] = f.vaultSignIn(secretOf(0x41));
   REQUIRE(made == "made");
   auto tok = f.token({remote, cookie(session), {"Origin", ownOrigin}});
   REQUIRE(tok.size() == 43);
   const std::string host = "x-http.psibase.io";
   auto              page = [&]() -> std::vector<HttpHeader>
   { return {remote, {"Origin", ownOrigin}, {"Authorization", "Bearer padm." + tok}}; };
   // Somebody signed in to nothing
   auto keys = [&] { return f.send("GET", "/native/admin/keys", "", {remote}).status; };

   CHECK(keys() == HttpStatus::unauthorized);
   // (The fault: an admin's own request, or a slip of a tool, leaving the
   // node's native routes with nobody asked before they answer.)
   CHECK(f.send("POST", "/unregister_server", R"("x-admin")", page(), host).status ==
         HttpStatus::forbidden);
   CHECK(keys() == HttpStatus::unauthorized);
   CHECK(f.send("POST", "/register_server", R"({"service":"x-admin","server":"x-sites"})", page(),
                host)
             .status == HttpStatus::forbidden);
   CHECK(keys() == HttpStatus::unauthorized);
   // Saying again what is so is taken, and another service's server is
   // registered and unregistered as before
   CHECK(f.send("POST", "/register_server", R"({"service":"x-admin","server":"x-admin"})", page(),
                host)
             .status == HttpStatus::ok);
   CHECK(f.send("POST", "/register_server", R"({"service":"x-nothing","server":"x-sites"})",
                page(), host)
             .status == HttpStatus::ok);
   CHECK(f.send("POST", "/unregister_server", R"("x-nothing")", page(), host).status ==
         HttpStatus::ok);
   CHECK(keys() == HttpStatus::unauthorized);
}

TEST_CASE("x-proxy: a chain host routed through it is held to whether visitors must sign in")
{
   DefaultTestChain chain;
   Fixture          f(chain);
   const std::string query = R"({ getAccount(accountName: "accounts") { accountNum } })";
   // Somebody signed in to nothing asks an app of the chain a question
   auto visitor = [&]
   {
      auto reply = f.t.http(HttpRequest{.host        = "accounts.psibase.io",
                                        .method      = "POST",
                                        .target      = "/graphql",
                                        .contentType = "application/graphql",
                                        .headers     = {remote},
                                        .body = std::vector<char>(query.begin(), query.end())});
      return std::pair{reply.status, text(reply)};
   };
   auto gate = [&](bool required)
   {
      REQUIRE(f.send("PUT", "/identity_gate", required ? R"({"required":true})" : R"({"required":false})",
                     {}, "x-http.psibase.io")
                  .status == HttpStatus::ok);
   };
   // The node's admin installs x-proxy (it is not one of a node's first
   // services) and routes the app's host through it
   {
      auto code  = readWholeFile("XProxy.wasm");
      auto reply = f.t.http(HttpRequest{.host        = "x-admin.psibase.io",
                                        .method      = "PUT",
                                        // (as a node's own services are: it acts for the chain's HTTP service)
                                        .target      = "/services/x-proxy?isPrivileged=1",
                                        .contentType = "application/wasm",
                                        .body        = std::move(code)});
      REQUIRE(reply.status == HttpStatus::ok);
   }
   for (std::string row : {R"({"service":"x-proxy","server":"x-proxy"})",
                           R"({"service":"accounts","server":"x-proxy"})"})
      REQUIRE(f.send("POST", "/register_server", row, {}, "x-http.psibase.io").status ==
              HttpStatus::ok);
   gate(false);
   {
      auto [status, body] = visitor();
      INFO(body);
      CHECK(status == HttpStatus::ok);
   }
   gate(true);
   // (The fault: a host that goes through x-proxy answering somebody the
   // node answers nowhere else.)
   auto [status, body] = visitor();
   INFO(body);
   CHECK(status == HttpStatus::unauthorized);
   CHECK(body == R"({"error":"sign-in required"})");
   // Somebody who is signed in is answered through it
   auto alice = chain.addAccount("alice");
   auto token = chain.login(alice, SystemService::Accounts::service);
   auto reply = f.t.http(HttpRequest{.host        = "accounts.psibase.io",
                                     .method      = "POST",
                                     .target      = "/graphql",
                                     .contentType = "application/graphql",
                                     .headers     = {remote, {"Authorization", "Bearer " + token}},
                                     .body = std::vector<char>(query.begin(), query.end())});
   INFO(text(reply));
   CHECK(reply.status == HttpStatus::ok);
}

TEST_CASE("forwarded headers: a proxy on the node's UNIX socket is believed about the scheme")
{
   // A proxy that serves TLS in front of the node reaches it over its
   // UNIX socket (the tester's connection is one) and says how its own
   // client came. (On a TLS connection the same headers are a client's
   // words: that half is walked on a real listener, production-join.mjs.)
   Fixture f;
   f.start(password);
   auto location = [](const HttpReply& reply) -> std::string
   {
      for (const auto& h : reply.headers)
         if (h.matches("location"))
            return h.value;
      return {};
   };
   // A node with no chain sends a page to its admin page: from an address
   // of no service (x-http answers) and from the sign-up service's
   for (std::string host : {"tokens.psibase.io", "x-signup.psibase.io"})
   {
      INFO(host);
      // (The fault: the proxy's word not taken, and a visitor who came by
      // https sent on to an http address.)
      CHECK(location(f.send("GET", "/", "", {remote, {"X-Forwarded-Proto", "https"}}, host)) ==
            "https://x-admin.psibase.io/");
      // ... and one who came without TLS is sent to the same address with
      // it, before anything else (the node's https rule)
      auto plain = f.send("GET", "/", "", {remote, {"X-Forwarded-Proto", "http"}}, host);
      CHECK(plain.status == HttpStatus::permanentRedirect);
      CHECK(location(plain) == "https://" + host + "/");
   }
}

TEST_CASE("x-admin: an appointed account's session cookie counts only on a request of the admin page's own")
{
   // A chain account that was appointed a node admin, signed in on the
   // admin host: its session there is a cookie too, which a browser sends
   // with what a page of any host of this network asks of the admin host.
   DefaultTestChain chain;
   Fixture          f(chain);
   auto             alice = chain.addAccount("alice");
   REQUIRE(f.send("POST", "/admin_accounts", R"({"account":"alice","admin":true})").status ==
           HttpStatus::ok);
   auto             aliceToken = chain.login(alice, SystemService::Accounts::service);
   const HttpHeader byCookie{"Cookie", "__Host-SESSION=" + aliceToken};
   using Headers = std::vector<HttpHeader>;

   // (The fault: the cookie honoured for a plain read that another host's
   // page caused.) Known and not allowed: 403, as every refused cookie of
   // an account is.
   for (const Headers& from :
        {Headers{{"Sec-Fetch-Site", "same-site"}, {"Origin", "https://x-ipfs.psibase.io"}},
         Headers{{"Sec-Fetch-Site", "same-site"}},
         Headers{{"Sec-Fetch-Site", "cross-site"}, {"Origin", "https://elsewhere.example"}},
         Headers{{"Origin", "https://x-ipfs.psibase.io"}},
         // a caller that says nothing of where it is from
         Headers{}})
   {
      Headers headers{remote, byCookie};
      headers.insert(headers.end(), from.begin(), from.end());
      INFO(from.size() << " " << (from.empty() ? "" : from.front().value));
      auto reply = f.send("GET", "/config", "", headers);
      CHECK(reply.status == HttpStatus::forbidden);
      CHECK(text(reply).find("\"listen\"") == std::string::npos);
      // ... and on another host of the node, where the admin page's own
      // origin is the one that counts
      CHECK(f.send("GET", "/peers", "", headers, "x-peers.psibase.io").status ==
            HttpStatus::forbidden);
   }
   // The admin page's own requests are served: on its host ...
   CHECK(f.send("GET", "/config", "", {remote, byCookie, {"Sec-Fetch-Site", "same-origin"}})
             .status == HttpStatus::ok);
   CHECK(f.send("GET", "/config", "", {remote, byCookie, {"Origin", ownOrigin}}).status ==
         HttpStatus::ok);
   // ... and what it asks of another host of the node, which a browser
   // sends with the page's origin
   CHECK(f.send("GET", "/peers", "",
                {remote, byCookie, {"Sec-Fetch-Site", "same-site"}, {"Origin", ownOrigin}},
                "x-peers.psibase.io")
             .status == HttpStatus::ok);
}

TEST_CASE("x-admin: where the chain's boot stands is the node's to say")
{
   // GET /boot: what a page that was loaded again, or that lost an answer
   // while it booted a chain, goes by.
   SECTION("a node with no chain")
   {
      Fixture f;
      f.start(password);
      auto boot = as<BootSaid>(f.send("GET", "/boot"));
      CHECK(!boot.chain);
      CHECK(!boot.finished);
      CHECK(boot.left == 0);
      // An admin's to ask
      CHECK(f.send("GET", "/boot", "", {remote}).status == HttpStatus::unauthorized);
      CHECK(f.send("POST", "/boot", "{}").status == HttpStatus::methodNotAllowed);
   }
   SECTION("a chain whose boot ran to its end")
   {
      DefaultTestChain chain;
      Fixture          f(chain);
      auto             boot = as<BootSaid>(f.send("GET", "/boot"));
      // (The fault: a chain that is whole said to be part-way, or the other
      // way round: the page then sends its operator to start again, or
      // shows a chain that takes nothing as ready.)
      CHECK(boot.chain);
      CHECK(boot.finished);
      CHECK(boot.left == 0);
   }
}

// ------------------------------------------------------------ the hand-over
//
// THE PRODUCER'S ACCOUNT IS HANDED TO A PERSON'S KEYS (src/Handover.cpp):
// an admin begins a request with a touch, which is spent there on one
// signature; anybody may ask whether a pair is the one that is out; the
// keys come back with a proof, which is checked before the node's key
// signs the one transaction x-admin itself writes.

namespace
{
   using Proof = LocalService::HandoverProof::Bytes;

   // The order of secp256k1, big-endian
   constexpr std::array<unsigned char, 32> orderK1 = {
       0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe,
       0xba, 0xae, 0xdc, 0xe6, 0xaf, 0x48, 0xa0, 0x3b, 0xbf, 0xd2, 0x5e, 0x8c, 0xd0, 0x36, 0x41, 0x41};

   std::vector<unsigned char> bytesOf(std::string_view lowerHex)
   {
      auto out = HandoverProof::fromLowerHex(lowerHex);
      REQUIRE(out.has_value());
      return *out;
   }

   // The same signature with s replaced by n - s: as good to the curve,
   // and not what a hand-over takes
   std::string highS(std::string_view proof)
   {
      auto rs     = bytesOf(proof);
      int  borrow = 0;
      for (int i = 31; i >= 0; --i)
      {
         int d      = orderK1[i] - rs[32 + i] - borrow;
         borrow     = d < 0;
         rs[32 + i] = static_cast<unsigned char>(d + (borrow ? 256 : 0));
      }
      return hex(std::span<const unsigned char>{rs});
   }

   // A DER SubjectPublicKeyInfo of a secp256k1 key with its point
   // compressed, whichever way it was written
   std::vector<unsigned char> compressed(const std::vector<unsigned char>& spki)
   {
      auto point = verifier::ecPoint(spki, KeyType::secp256k1);
      REQUIRE(!point.empty());
      if (point.size() == 33)
         return spki;
      REQUIRE(point.size() == 65);
      auto out = bytesOf("3036301006072a8648ce3d020106052b8104000a032200");
      out.push_back(0x02 | (point[64] & 1));
      out.insert(out.end(), point.begin() + 1, point.begin() + 33);
      return out;
   }

   // A key somebody holds, and its proofs
   struct HeldKey
   {
      PrivateKeyInfo             priv = PrivateKeyInfo::create("secp256k1");
      std::vector<unsigned char> spki = compressed(getSubjectPublicKeyInfo(priv).data);
      std::string                proof(const Checksum256& digest) const
      {
         auto rs = SystemService::AuthSig::sign(priv, digest);
         return hex(std::span<const unsigned char>{rs});
      }
   };

   // The test vector of the Vault page's signing half
   // (packages/user/Vault/ui/src/passkey/handover-proof.test.ts)
   namespace vector
   {
      const Checksum256 chainId = [] {
         Checksum256 id;
         for (std::size_t i = 0; i < id.size(); ++i)
            id[i] = static_cast<std::uint8_t>(i);
         return id;
      }();
      const std::string account = "prod";
      const std::string state   = "0123456789abcdefghijklmnopqrstuvwxyzABCDEF_-";
      const std::string digest  = "700a2eebece945db634380d5baca0731eaf28a1f3be50a7bd185a39ae8463d48";
      const std::string owner =
          "3036301006072a8648ce3d020106052b8104000a03220003ae9db95f99156a9c9afb09a523a61c27c3b8e6c57"
          "421e92580a6b5d21b359233";
      const std::string active =
          "3036301006072a8648ce3d020106052b8104000a03220002abcf3028dedfcf8ac8e4a58abad6eac8923b66ba5"
          "c1de39c4d5918edbde292d6";
      const std::string ownerProof =
          "3be8886cd97dda18071950e1156036be8afeae6ed159c2e5406fefaecfb38981088320cd26132452d48ff0cd4"
          "50ea56b566315e424af8f1fd03cbceb85bcd9b4";
      const std::string activeProof =
          "9849e856b2f114897b58c43cd7234b7dfc0e8b9d906f311fe7ac084e4d86612e20ff7fa27f7b6dbf79253d184"
          "60cf7f5b733ea58f20290023b2fd4bf8fb0f856";
   }  // namespace vector
}  // namespace

TEST_CASE("hand-over proof: each key signs this chain, the account and the request, and nothing else is taken")
{
   namespace v = vector;
   using HandoverProof::refusal;
   const auto digest = HandoverProof::digest(v::chainId, v::account, v::state);
   const auto owner  = bytesOf(v::owner);
   const auto active = bytesOf(v::active);

   // THE VECTOR: the digest is the one the signing half made, and each
   // key's proof is its own. (The fault: the two halves disagreeing about
   // what is signed: no person's keys would ever be taken.)
   CHECK(hex(std::span<const unsigned char>{digest}) == v::digest);
   CHECK(!refusal(owner, digest, v::ownerProof));
   CHECK(!refusal(active, digest, v::activeProof));

   // ONE KEY'S PROOF IS NOT THE OTHER'S. (The fault: one proof checked
   // twice, or a proof checked against either key: an account set under a
   // key nobody showed they hold.)
   CHECK(refusal(owner, digest, v::activeProof));
   CHECK(refusal(active, digest, v::ownerProof));

   // ONE BIT OF THE STATE, THE ACCOUNT OR THE CHAIN ID. (The fault: a
   // member left out of what is signed: a proof made for another request,
   // another account or another chain taken here.)
   {
      auto state = v::state;
      state[7] ^= 1;
      auto account = v::account;
      account[0] ^= 1;
      auto chainId = v::chainId;
      chainId[31] ^= 1;
      // (Each member by itself, so that a member left out is seen as that member.)
      const auto otherState   = HandoverProof::digest(v::chainId, v::account, state);
      const auto otherAccount = HandoverProof::digest(v::chainId, account, v::state);
      const auto otherChain   = HandoverProof::digest(chainId, v::account, v::state);
      CHECK(otherState != digest);
      CHECK(refusal(owner, otherState, v::ownerProof));
      CHECK(refusal(active, otherState, v::activeProof));
      CHECK(otherAccount != digest);
      CHECK(refusal(owner, otherAccount, v::ownerProof));
      CHECK(refusal(active, otherAccount, v::activeProof));
      CHECK(otherChain != digest);
      CHECK(refusal(owner, otherChain, v::ownerProof));
      CHECK(refusal(active, otherChain, v::activeProof));
      // (A length taken from one member and given to the next is another value.)
      CHECK(HandoverProof::digest(v::chainId, "pro", "d" + v::state) != digest);
   }

   // THE HIGH-S TWIN: (r, n - s) is as good a signature to the curve.
   // (The fault: a second proof anybody can make from the first.)
   {
      auto twin = highS(v::ownerProof);
      CHECK(twin != v::ownerProof);
      CHECK(twin.substr(0, 64) == v::ownerProof.substr(0, 64));
      CHECK(highS(twin) == v::ownerProof);
      auto why = refusal(owner, digest, twin);
      REQUIRE(why.has_value());
      CHECK(*why == "the proof is a signature in a form that is not taken");
   }

   // 63 AND 65 BYTES, and what is not lower-case hex. (The fault: a
   // signature read from the front of a longer text, or padded.)
   {
      auto shortBy = refusal(owner, digest, v::ownerProof.substr(0, 126));
      auto longBy  = refusal(owner, digest, v::ownerProof + "00");
      REQUIRE(shortBy.has_value());
      REQUIRE(longBy.has_value());
      CHECK(*shortBy == "the proof is not a signature of the right length");
      CHECK(*longBy == "the proof is not a signature of the right length");
      CHECK(refusal(owner, digest, ""));
      auto capitals = v::ownerProof;
      for (auto& c : capitals)
         c = static_cast<char>(std::toupper(static_cast<unsigned char>(c)));
      CHECK(refusal(owner, digest, capitals));
   }

   // ANOTHER KIND OF KEY. (The fault: a key the hand-over cannot check
   // set on the account; a second writing of the same key.)
   {
      auto p256 = getSubjectPublicKeyInfo(PrivateKeyInfo::create("secp256r1")).data;
      auto why  = refusal(p256, digest, v::ownerProof);
      REQUIRE(why.has_value());
      CHECK(*why == "the key is not one this hand-over takes");
      // The same key with its point written out in full
      HeldKey held;
      auto    full = getSubjectPublicKeyInfo(held.priv).data;
      if (verifier::ecPoint(full, KeyType::secp256k1).size() == 65)
         CHECK(refusal(full, digest, held.proof(digest)));
      CHECK(!refusal(held.spki, digest, held.proof(digest)));
      CHECK(refusal(std::span<const unsigned char>{owner}.first(owner.size() - 1), digest,
                    v::ownerProof));
   }
}

namespace
{
   const std::string handoverState = "q7Vd0hJm2r_x-AbCdEfGhIjKlMnOpQrStUvWxYz01234";
   const std::string otherState    = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

   std::string beginBody(const std::string& account,
                         const std::string& value,
                         const std::string& touch = "")
   {
      return std::format(R"({{"account":"{}","state":"{}"{}}})", account, value,
                         touch.empty() ? "" : ",\"touch\":" + touch);
   }
   std::string finishBody(const std::string& value)
   {
      return std::format(R"({{"state":"{}"}})", value);
   }
   // Whether a pair is pending, as a browser that is nobody to this node asks
   HttpStatus pendingStatus(Fixture& f, const std::string& account, const std::string& value)
   {
      return f.send("GET", "/handover/pending?account=" + account + "&state=" + value, "", {remote})
          .status;
   }
   // The answer of POST /handover/complete
   struct Signed
   {
      std::string id;
      std::string transaction;
      PSIO_REFLECT(Signed, id, transaction)
   };
   // What a refusal said
   std::string said(const HttpReply& reply)
   {
      return as<Refusal>(HttpReply{.status = HttpStatus::ok, .body = reply.body}).error;
   }
}  // namespace

TEST_CASE("x-admin: the admin page's request for a person's keys is the node's to vouch for")
{
   // (A test node: its socket is the admin, and its vault asks for no touch.)
   Fixture f;
   f.start(password);
   f.setProducer("prod");
   // The node's key for the producer's account, made as a boot makes it
   REQUIRE(f.post("/vault/account-key", R"({"label":"node.account.producer"})").status ==
           HttpStatus::ok);
   const std::string& state  = handoverState;
   const std::string& other  = otherState;
   const std::string  signIn = "https://supervisor.psibase.io";
   auto header = [](const HttpReply& reply, std::string_view name) -> std::string
   {
      for (const auto& h : reply.headers)
         if (h.matches(name))
            return h.value;
      return {};
   };
   auto pending = [&](const std::string& account, const std::string& value,
                      std::vector<HttpHeader> headers = {})
   {
      // (Asked by a browser that is nobody to this node: not its socket,
      // no cookie, no token.)
      headers.push_back(remote);
      return f.send("GET", "/handover/pending?account=" + account + "&state=" + value, "",
                    std::move(headers));
   };
   auto begin = [&](const std::string& account, const std::string& value,
                    std::vector<HttpHeader> headers = {})
   { return f.post("/handover/begin", beginBody(account, value), std::move(headers)); };
   auto finish = [&](const std::string& value, std::vector<HttpHeader> headers = {})
   { return f.post("/handover/finish", finishBody(value), std::move(headers)); };

   SECTION("nothing is pending until an admin begins a request")
   {
      CHECK(pending("prod", state).status == HttpStatus::notFound);
   }
   SECTION("a pair an admin began is pending for exactly that pair, and says nothing else")
   {
      auto begun = begin("prod", state);
      INFO(text(begun));
      CHECK(begun.status == HttpStatus::noContent);
      CHECK(begun.body.empty());
      auto reply = pending("prod", state);
      CHECK(reply.status == HttpStatus::noContent);
      CHECK(reply.body.empty());
      // (The fault: a pair somebody made up, or the right value for another
      // account, vouched for: the sign-in page would offer on a link's word.)
      CHECK(pending("prod", other).status == HttpStatus::notFound);
      CHECK(pending("mallory", state).status == HttpStatus::notFound);
      CHECK(pending("prod", state.substr(0, 42)).status == HttpStatus::notFound);
      CHECK(pending("prod", state + "A").status == HttpStatus::notFound);
      CHECK(pending("prod", "").status == HttpStatus::notFound);
      CHECK(pending("", state).status == HttpStatus::notFound);
      CHECK(pending("prod", other).body.empty());
      // And it is still pending: asking does not use it up.
      CHECK(pending("prod", state).status == HttpStatus::noContent);
   }
   SECTION("only an admin begins or finishes one")
   {
      // (The fault: anybody registering a pair of their own, which the
      // sign-in page would then take for the admin page's.)
      CHECK(begin("prod", state, {remote}).status == HttpStatus::unauthorized);
      CHECK(pending("prod", state).status == HttpStatus::notFound);
      CHECK(begin("prod", state).status == HttpStatus::noContent);
      CHECK(finish(state, {remote}).status == HttpStatus::unauthorized);
      CHECK(f.post("/handover/complete", "{}", {remote}).status == HttpStatus::unauthorized);
      CHECK(pending("prod", state).status == HttpStatus::noContent);
      CHECK(f.send("GET", "/handover/begin").status == HttpStatus::methodNotAllowed);
      CHECK(pending("prod", state).status == HttpStatus::noContent);
   }
   SECTION("a newer request takes the place of the one before")
   {
      CHECK(begin("prod", state).status == HttpStatus::noContent);
      CHECK(begin("prod", other).status == HttpStatus::noContent);
      // (The fault: an old value, which a link may still carry, good for as
      // long as any request is out.)
      CHECK(pending("prod", state).status == HttpStatus::notFound);
      CHECK(pending("prod", other).status == HttpStatus::noContent);
   }
   SECTION("finishing ends the request it names and no other")
   {
      CHECK(begin("prod", state).status == HttpStatus::noContent);
      // (The fault: a page that finishes an old request, or any admin
      // request with no value at all, ending the one that is out now.)
      CHECK(finish(other).status == HttpStatus::noContent);
      CHECK(pending("prod", state).status == HttpStatus::noContent);
      CHECK(finish(state.substr(0, 42)).status == HttpStatus::noContent);
      CHECK(pending("prod", state).status == HttpStatus::noContent);
      CHECK(f.post("/handover/finish", "{}").status == HttpStatus::badRequest);
      CHECK(f.post("/handover/finish", R"({"state":7})").status == HttpStatus::badRequest);
      CHECK(pending("prod", state).status == HttpStatus::noContent);
      CHECK(finish(state).status == HttpStatus::noContent);
      // (The fault: the entry link good a second time, after its return was taken.)
      CHECK(pending("prod", state).status == HttpStatus::notFound);
      // Finishing when nothing is out is no error.
      CHECK(finish(state).status == HttpStatus::noContent);
   }
   SECTION("a request runs out after ten minutes")
   {
      CHECK(begin("prod", state).status == HttpStatus::noContent);
      auto table = XAdmin{}.open<HandoverRequestTable>();
      auto row   = table.get({});
      REQUIRE(row.has_value());
      auto now = std::chrono::duration_cast<std::chrono::microseconds>(
                     std::chrono::system_clock::now().time_since_epoch())
                     .count();
      // (Ten minutes from when it was begun, give or take the test's own time.)
      CHECK(row->expires > now + std::int64_t{9} * 60 * 1'000'000);
      CHECK(row->expires <= now + std::int64_t{10} * 60 * 1'000'000);
      // What is kept: the pair, the time, whose it is. Nothing of a touch.
      CHECK(row->account == "prod");
      CHECK(row->state == state);
      CHECK(row->session.empty());
      CHECK(!row->used);
      row->expires = now - 1;
      table.put(*row);
      CHECK(pending("prod", state).status == HttpStatus::notFound);
   }
   SECTION("a request whose signature was asked for is not pending")
   {
      // (The fault: the entry link offering again after the hand-over was signed.)
      CHECK(begin("prod", state).status == HttpStatus::noContent);
      auto table = XAdmin{}.open<HandoverRequestTable>();
      auto row   = table.get({});
      REQUIRE(row.has_value());
      row->used = true;
      table.put(*row);
      CHECK(pending("prod", state).status == HttpStatus::notFound);
   }
   SECTION("what is not an account's name or a plain value is not begun")
   {
      for (const std::string bad :
           {std::string{"short"}, std::string{"has space in it 0123456789"},
            std::string{"amp&ersand0123456789"}, std::string(65, 'a')})
         CHECK(begin("prod", bad).status == HttpStatus::badRequest);
      CHECK(begin("Not A Name", state).status == HttpStatus::badRequest);
      CHECK(begin("", state).status == HttpStatus::badRequest);
      // A member nobody asked for; on a test node, a touch
      CHECK(f.post("/handover/begin",
                   std::format(R"({{"account":"prod","state":"{}","also":1}})", state))
                .status == HttpStatus::badRequest);
      CHECK(f.post("/handover/begin", beginBody("prod", state, R"({"nonce":"AA","box":"AA"})"))
                .status == HttpStatus::badRequest);
      CHECK(pending("prod", state).status == HttpStatus::notFound);
   }
   SECTION("only this node's producer account is begun, and a value that is held is begun again for it")
   {
      // (The fault: a request for an account the node's key does not sign
      // for registered, and on a node a passkey unlocks a touch spent on
      // it: it could never be finished.)
      for (const std::string other : {"mallory", "alice", "produ", "prod1"})
      {
         auto reply = begin(other, state);
         INFO(text(reply));
         CHECK(reply.status == HttpStatus::forbidden);
         CHECK(said(reply) == other + " is not this node's producer account, which is prod.");
         CHECK(pending(other, state).status == HttpStatus::notFound);
      }
      CHECK(begin("prod", state).status == HttpStatus::noContent);
      // (And not for another account once a value is held.)
      auto reply = begin("mallory", state);
      CHECK(reply.status == HttpStatus::forbidden);
      CHECK(pending("prod", state).status == HttpStatus::noContent);
      CHECK(pending("mallory", state).status == HttpStatus::notFound);
      // The same account: begun again, with ten minutes from now
      auto table = XAdmin{}.open<HandoverRequestTable>();
      auto row   = table.get({});
      REQUIRE(row.has_value());
      row->expires -= std::int64_t{5} * 60 * 1'000'000;
      row->used = true;
      table.put(*row);
      CHECK(begin("prod", state).status == HttpStatus::noContent);
      auto again = table.get({});
      REQUIRE(again.has_value());
      CHECK(again->expires > row->expires + std::int64_t{4} * 60 * 1'000'000);
      CHECK(!again->used);
      CHECK(pending("prod", state).status == HttpStatus::noContent);
      // A node that names no producer begins nothing.
      f.setProducer("");
      auto none = begin("prod", otherState);
      CHECK(none.status == HttpStatus::forbidden);
      CHECK(said(none) == "This node has no producer account set.");
      CHECK(pending("prod", otherState).status == HttpStatus::notFound);
   }
   SECTION("no key for the producer's account in the vault: nothing is begun")
   {
      // (The fault: a row kept for a grant the vault did not make.)
      Fixture bare;
      bare.start(password);
      bare.setProducer("prod");
      auto reply = bare.post("/handover/begin", beginBody("prod", state));
      INFO(text(reply));
      CHECK(reply.status == HttpStatus::forbidden);
      CHECK(pendingStatus(bare, "prod", state) == HttpStatus::notFound);
   }
   SECTION("the answer is readable by the sign-in page's origin and by no other")
   {
      CHECK(begin("prod", state).status == HttpStatus::noContent);
      auto mine = pending("prod", state, {{"Origin", signIn}});
      CHECK(mine.status == HttpStatus::noContent);
      CHECK(header(mine, "access-control-allow-origin") == signIn);
      CHECK(header(mine, "access-control-allow-credentials") == "");
      // (The fault: any page of any site, or any other app of this network,
      // able to read whether a pair is pending.)
      for (const std::string origin :
           {std::string{"https://evil.example"}, std::string{"https://tokens.psibase.io"},
            std::string{"https://supervisor.other.io"}, std::string{"http://supervisor.psibase.io"},
            std::string{"https://supervisor.psibase.io.evil.example"}, std::string{"null"}})
      {
         auto reply = pending("prod", state, {{"Origin", origin}});
         CHECK(header(reply, "access-control-allow-origin") == "");
      }
      CHECK(header(pending("prod", state), "access-control-allow-origin") == "");
      // A page that is refused the answer is refused it for a pair that is
      // not pending too: the header does not depend on the answer.
      CHECK(header(pending("prod", other, {{"Origin", signIn}}), "access-control-allow-origin") ==
            signIn);
   }
}

// THE WHOLE OF IT ON A NODE A PASSKEY UNLOCKS, with a chain: the touch is
// spent at the begin, the proof is checked against the row, the
// transaction is x-admin's own and the chain takes it.
TEST_CASE("x-admin hand-over: the touch is spent at the begin, and the keys are taken only with a proof for this request")
{
   // (A chain of a node nobody signed in to: the vault is the passkey's to make.)
   DefaultTestChain chain{DefaultTestChain::defaultPackages(), false, {}, true, false};
   Fixture          f(chain);
   f.setPassword(password);
   REQUIRE(cookieOf(f.enroll()).size() == 43);
   const auto u         = secretOf(0x41);
   auto [made, session] = f.vaultSignIn(u);
   REQUIRE(made == "made");
   const std::vector<HttpHeader> mine{remote, cookie(session)};
   // A second sign-in with the same passkey: another admin session
   auto [again, session2] = f.vaultSignIn(u);
   REQUIRE(session2 != session);
   const std::vector<HttpHeader> theirs{remote, cookie(session2)};

   // The account that is handed over, and the one the boot leaves holding
   // the node's key for it
   auto prod = chain.addAccount("prod");
   chain.addAccount("fndrkey");
   f.setProducer("prod");
   const std::string& state = handoverState;

   // The node's key for the producer's account, made as a boot makes it
   {
      auto key = f.post("/vault/account-key", R"({"label":"node.account.producer"})", mine);
      INFO(text(key));
      REQUIRE(key.status == HttpStatus::ok);
   }

   auto status = chain.kvGet<StatusRow>(StatusRow::db, StatusRow::key());
   REQUIRE(status.has_value());
   const auto chainId = status->chainId;

   HeldKey owner, active;
   auto    digestOf = [&](const Checksum256& chain_, const std::string& account,
                          const std::string& value)
   { return HandoverProof::digest(chain_, account, value); };
   const auto digest = digestOf(chainId, "prod", state);
   auto block = [&](const std::string& account, const std::string& ownerKey,
                    const std::string& ownerProof, const std::string& activeKey,
                    const std::string& activeProof, const std::string& ownerSeq = "0")
   {
      return std::format(R"({{"account":"{}","owner":{{"key":"{}","seq":"{}"}},)"
                         R"("active":{{"key":"{}","seq":"0"}},"proof":{{"owner":"{}","active":"{}"}}}})",
                         account, ownerKey, ownerSeq, activeKey, ownerProof, activeProof);
   };
   const auto ownerHex  = hex(std::span<const unsigned char>{owner.spki});
   const auto activeHex = hex(std::span<const unsigned char>{active.spki});
   const auto good =
       block("prod", ownerHex, owner.proof(digest), activeHex, active.proof(digest));
   auto complete = [&](const std::string& blockJson, const std::vector<HttpHeader>& headers,
                       const std::string& value = handoverState)
   {
      return f.post("/handover/complete",
                    std::format(R"({{"state":"{}","block":{}}})", value, blockJson), headers);
   };
   auto begin = [&](const std::string& account, const std::string& value,
                    const std::string& touch, const std::vector<HttpHeader>& headers)
   { return f.post("/handover/begin", beginBody(account, value, touch), headers); };
   auto row = [&] { return XAdmin{}.open<HandoverRequestTable>().get({}); };

   // ---- THE BEGIN, on a node a passkey unlocks

   // WITHOUT A TOUCH NOTHING IS BEGUN. (The fault: the session alone taken
   // for the admin's consent; a row with no grant behind it.)
   CHECK(begin("prod", state, "", mine).status == HttpStatus::badRequest);
   CHECK(pendingStatus(f, "prod", state) == HttpStatus::notFound);
   // A touch that is another passkey's secret: the vault's own refusal.
   CHECK(begin("prod", state, f.touch(session, secretOf(0x42)), mine).status ==
         HttpStatus::forbidden);
   CHECK(pendingStatus(f, "prod", state) == HttpStatus::notFound);
   // WHO HAS NO PASSKEY'S SESSION, on a node where one is required. (The
   // fault: the test node's rule, "no session, no touch", applied to a
   // node a passkey unlocks: anybody the node calls an admin by some other
   // way beginning a hand-over.)
   std::optional<HttpHeader> appointed;
   {
      // The node's socket: no admin at all here
      CHECK(f.post("/handover/begin", beginBody("prod", state)).status == HttpStatus::unauthorized);
      // A chain account appointed as admin: an admin, and not the vault's
      auto alice = chain.addAccount("alice");
      REQUIRE(f.send("POST", "/admin_accounts", R"({"account":"alice","admin":true})",
                     {remote, cookie(session), {"Origin", ownOrigin}})
                  .status == HttpStatus::ok);
      const HttpHeader byBearer{"Authorization",
                                "Bearer " + chain.login(alice, SystemService::Accounts::service)};
      appointed = byBearer;
      for (const auto& body : {beginBody("prod", state), beginBody("prod", state, f.touch(session, u))})
      {
         auto reply = f.post("/handover/begin", body, {remote, byBearer});
         INFO(text(reply));
         CHECK(reply.status == HttpStatus::forbidden);
         CHECK(said(reply).starts_with("Only an admin signed in with a passkey"));
      }
      CHECK(complete(good, {remote, byBearer}).status == HttpStatus::forbidden);
      CHECK(pendingStatus(f, "prod", state) == HttpStatus::notFound);
   }

   // WITH THIS PASSKEY'S TOUCH: begun, and the answer says nothing.
   const auto firstTouch = f.touch(session, u);
   {
      auto reply = begin("prod", state, firstTouch, mine);
      INFO(text(reply));
      REQUIRE(reply.status == HttpStatus::noContent);
      CHECK(reply.body.empty());
      CHECK(pendingStatus(f, "prod", state) == HttpStatus::noContent);
      auto kept = row();
      REQUIRE(kept.has_value());
      CHECK(kept->account == "prod");
      CHECK(kept->state == state);
      CHECK(kept->session.size() == 64);
      CHECK(!kept->used);
   }
   // THE TOUCH WAS SPENT THERE: the same touch does nothing else. (The
   // fault: a touch kept for later, by the node or by whoever saw it:
   // good for any one act on the vault.)
   {
      auto reply = f.post("/vault/sign-as-accounts",
                          std::format(R"({{"label":"node.account.producer","value":"{}","touch":{}}})",
                                      b64(std::string(32, '\x5a')), firstTouch),
                          mine);
      INFO(text(reply));
      CHECK(reply.status == HttpStatus::forbidden);
      CHECK(f.post("/vault/set-secret",
                   std::format(R"({{"label":"x-signup.github","value":"v","touch":{}}})", firstTouch),
                   mine)
                .status == HttpStatus::forbidden);
   }
   // A VALUE THAT IS HELD is not begun by another admin session, nor for
   // another account. (The fault: a second session having a grant made
   // for a request whose return it can then complete.)
   const auto mySession = row()->session;
   CHECK(begin("prod", state, f.touch(session2, u), theirs).status == HttpStatus::conflict);
   {
      auto kept = row();
      REQUIRE(kept.has_value());
      CHECK(kept->session == mySession);
   }
   // ANOTHER ACCOUNT THAN THE NODE'S PRODUCER is not begun, and the touch
   // that came with it is not spent: it then begins the true request.
   // (The fault: a wrong name costing the admin a touch, and leaving a
   // grant nothing can use.)
   {
      const auto touch = f.touch(session, u);
      auto       reply = begin("alice", state, touch, mine);
      INFO(text(reply));
      CHECK(reply.status == HttpStatus::forbidden);
      CHECK(said(reply) == "alice is not this node's producer account, which is prod.");
      auto kept = row();
      REQUIRE(kept.has_value());
      CHECK(kept->account == "prod");
      CHECK(begin("prod", state, touch, mine).status == HttpStatus::noContent);
   }
   // ONLY THE SESSION THAT BEGAN A REQUEST ENDS IT. (The fault: another
   // admin session, or an admin that is no passkey's, ending a request
   // that is out, under the person who is making its keys.)
   {
      CHECK(f.post("/handover/finish", finishBody(state), theirs).status == HttpStatus::noContent);
      CHECK(pendingStatus(f, "prod", state) == HttpStatus::noContent);
      REQUIRE(appointed.has_value());
      CHECK(f.post("/handover/finish", finishBody(state), {remote, *appointed}).status ==
            HttpStatus::forbidden);
      CHECK(pendingStatus(f, "prod", state) == HttpStatus::noContent);
      CHECK(f.post("/handover/finish", finishBody(state), mine).status == HttpStatus::noContent);
      CHECK(pendingStatus(f, "prod", state) == HttpStatus::notFound);
      REQUIRE(begin("prod", state, f.touch(session, u), mine).status == HttpStatus::noContent);
   }
   // (Whatever became of it above, the request is this session's for prod from here.)
   if (auto kept = row(); kept->session != mySession || kept->account != "prod")
   {
      XAdmin{}.open<HandoverRequestTable>().remove(*kept);
      REQUIRE(begin("prod", state, f.touch(session, u), mine).status == HttpStatus::noContent);
   }

   // ---- THE COMPLETE: what is refused, with the row and the grant left
   // as they were (the true keys are taken at the end)

   // (Each refusal is held by itself: where something that was to be
   // refused was signed instead, the request is begun again for the next.)
   auto heal = [&]
   {
      auto kept = row();
      if (!kept || kept->used || kept->account != "prod" || kept->state != state)
         REQUIRE(begin("prod", state, f.touch(session, u), mine).status == HttpStatus::noContent);
   };
   auto refusedWith = [&](const HttpReply& reply, HttpStatus expected, std::string_view words)
   {
      INFO(text(reply));
      CHECK(reply.status == expected);
      if (reply.status != HttpStatus::ok)
         CHECK(said(reply).find(words) != std::string::npos);
      auto kept = row();
      REQUIRE(kept.has_value());
      CHECK(!kept->used);
      heal();
   };
   // ANOTHER ADMIN SESSION. (The fault: the grant one admin touched for
   // redeemed by another session, for keys of its choosing.)
   refusedWith(complete(good, theirs), HttpStatus::forbidden, "another admin's sign-in");
   // ANOTHER ACCOUNT than the row's. (The fault: the account read from
   // what came back, not from what the admin touched for.)
   refusedWith(complete(block("alice", ownerHex, owner.proof(digestOf(chainId, "alice", state)),
                              activeHex, active.proof(digestOf(chainId, "alice", state))),
                        mine),
               HttpStatus::forbidden, "another account");
   // ANOTHER VALUE than the row's: nothing is waiting under it.
   refusedWith(complete(block("prod", ownerHex, owner.proof(digestOf(chainId, "prod", otherState)),
                              activeHex, active.proof(digestOf(chainId, "prod", otherState))),
                        mine, otherState),
               HttpStatus::gone, "ran out");
   // A BAD PROOF FOR THE OWNER KEY, and for the active key: each is the
   // other key's. (The fault: one of the two not checked.)
   refusedWith(complete(block("prod", ownerHex, active.proof(digest), activeHex, active.proof(digest)),
                        mine),
               HttpStatus::forbidden, "The owner key was not taken");
   refusedWith(complete(block("prod", ownerHex, owner.proof(digest), activeHex, owner.proof(digest)),
                        mine),
               HttpStatus::forbidden, "The active key was not taken");
   // THE HIGH-S TWIN of a true proof
   refusedWith(complete(block("prod", ownerHex, highS(owner.proof(digest)), activeHex,
                              active.proof(digest)),
                        mine),
               HttpStatus::forbidden, "a form that is not taken");
   refusedWith(complete(block("prod", ownerHex, owner.proof(digest), activeHex,
                              highS(active.proof(digest))),
                        mine),
               HttpStatus::forbidden, "a form that is not taken");
   // 63 AND 65 BYTES
   refusedWith(complete(block("prod", ownerHex, owner.proof(digest).substr(2), activeHex,
                              active.proof(digest)),
                        mine),
               HttpStatus::forbidden, "right length");
   refusedWith(complete(block("prod", ownerHex, owner.proof(digest), activeHex,
                              active.proof(digest) + "00"),
                        mine),
               HttpStatus::forbidden, "right length");
   // ANOTHER CURVE: a P-256 key, which the chain itself would take
   {
      auto p256 = getSubjectPublicKeyInfo(PrivateKeyInfo::create("secp256r1")).data;
      refusedWith(complete(block("prod", hex(std::span<const unsigned char>{p256}),
                                 owner.proof(digest), activeHex, active.proof(digest)),
                           mine),
                  HttpStatus::badRequest, "not of the kind a hand-over takes");
   }
   // ONE KEY FOR BOTH, with its true proof given twice. (The fault: an
   // account whose owner key and active key are one key.)
   refusedWith(complete(block("prod", ownerHex, owner.proof(digest), ownerHex, owner.proof(digest)),
                        mine),
               HttpStatus::badRequest, "are one key");
   // A KEY THAT IS NOT ITS PASSKEY'S FIRST
   refusedWith(complete(block("prod", ownerHex, owner.proof(digest), activeHex, active.proof(digest),
                              "1"),
                        mine),
               HttpStatus::badRequest, "not the first key");
   // A PROOF FOR ANOTHER CHAIN, ANOTHER ACCOUNT, ANOTHER REQUEST, each by
   // the true keys. (The fault: a proof made once, for anything, good
   // here: keys shown at another network, or to another node's admin
   // page, set on this account.)
   {
      auto otherChain = chainId;
      otherChain[0] ^= 1;
      for (const auto& wrong : {digestOf(otherChain, "prod", state), digestOf(chainId, "alice", state),
                                digestOf(chainId, "prod", otherState)})
         refusedWith(complete(block("prod", ownerHex, owner.proof(wrong), activeHex,
                                    active.proof(wrong)),
                              mine),
                     HttpStatus::forbidden, "does not show that the key is held");
   }
   // WHAT IS NOT THE ONE SHAPE
   refusedWith(complete(R"({"account":"prod"})", mine), HttpStatus::badRequest, "Expected");
   refusedWith(f.post("/handover/complete",
                      std::format(R"({{"state":"{}","block":{},"also":1}})", state, good), mine),
               HttpStatus::badRequest, "Expected");

   // A REQUEST THAT RAN OUT. (The fault: a row good for as long as it lies there.)
   {
      auto table = XAdmin{}.open<HandoverRequestTable>();
      auto kept  = *row();
      auto until = kept.expires;
      kept.expires = 1;
      table.put(kept);
      auto reply = complete(good, mine);
      INFO(text(reply));
      CHECK(reply.status == HttpStatus::gone);
      if (auto now = row(); now && !now->used)
      {
         kept.expires = until;
         table.put(kept);
      }
      heal();
   }

   // ---- THE TRUE KEYS, WITH THEIR PROOF: the answer is the transaction,
   // signed, and its id, and nothing else.
   auto take = [&](const HttpReply& reply)
   {
      INFO(text(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      auto json = psio::from_ijson<psio::json_value>(text(reply));
      REQUIRE(json.as_object());
      CHECK(json.as_object()->size() == 2);
      auto answer = psio::from_ijson<Signed>(text(reply));
      auto packed = rawBytes(answer.transaction);
      auto trx    = psio::from_pssz<SignedTransaction>(
          std::span<const char>{reinterpret_cast<const char*>(packed.data()), packed.size()});
      auto id = sha256(trx.transaction.data(), trx.transaction.size());
      CHECK(answer.id == hex(std::span<const unsigned char>{id}));
      return trx;
   };
   auto first = take(complete(good, mine));
   {
      // WHAT X-ADMIN WROTE: the account's keys are set to the two that
      // were proven, the account is put on them, and the account that
      // held the node's key is left able to do nothing. Nothing else.
      // (The fault: an action nobody consented to, signed as the
      // producer's account.)
      auto trx = first.transaction.unpack();
      REQUIRE(trx.actions.size() == 3);
      using SystemService::AuthSig::KeySpec;
      CHECK(trx.actions[0].sender == prod);
      CHECK(trx.actions[0].service == SystemService::AuthSig::AuthSig::service);
      CHECK(trx.actions[0].method == MethodNumber{"setKeys"});
      CHECK(trx.actions[0].rawData ==
            psio::to_pssz(std::tuple{KeySpec{SubjectPublicKeyInfo{owner.spki}, 0, {}},
                                     KeySpec{SubjectPublicKeyInfo{active.spki}, 0, {}}}));
      CHECK(trx.actions[1].sender == prod);
      CHECK(trx.actions[1].service == SystemService::Accounts::service);
      CHECK(trx.actions[1].method == MethodNumber{"setAuthServ"});
      CHECK(trx.actions[1].rawData ==
            psio::to_pssz(std::tuple{SystemService::AuthSig::AuthSig::service}));
      CHECK(trx.actions[2].sender == AccountNumber{"fndrkey"});
      CHECK(trx.actions[2].service == SystemService::Accounts::service);
      CHECK(trx.actions[2].method == MethodNumber{"setAuthServ"});
      CHECK(trx.actions[2].rawData == psio::to_pssz(std::tuple{AccountNumber{"auth-none"}}));
      REQUIRE(trx.claims.size() == 1);
      REQUIRE(first.proofs.size() == 1);
      CHECK(first.proofs[0].size() == 64);
   }
   // THE ROW IS USED: not pending, and not good a second time. (The
   // fault: a second transaction signed under one consent.)
   CHECK(pendingStatus(f, "prod", state) == HttpStatus::notFound);
   {
      auto kept = row();
      REQUIRE(kept.has_value());
      CHECK(kept->used);
      auto reply = complete(good, mine);
      INFO(text(reply));
      CHECK(reply.status == HttpStatus::gone);
   }

   // THE CHAIN TAKES IT: signed by the node's key for the account, over
   // exactly this transaction.
   {
      auto trace = chain.pushTransaction(first);
      INFO(show(false, trace));
      CHECK(!trace.error.has_value());
      // (Read as another account: prod now answers only to its new keys.)
      auto reader  = chain.addAccount("reader");
      auto account = chain.from(reader).to<SystemService::Accounts>().getAccount(prod).returnVal();
      REQUIRE(account.has_value());
      CHECK(account->authService == SystemService::AuthSig::AuthSig::service);
      auto founder = chain.from(reader)
                         .to<SystemService::Accounts>()
                         .getAccount(AccountNumber{"fndrkey"})
                         .returnVal();
      REQUIRE(founder.has_value());
      CHECK(founder->authService == AccountNumber{"auth-none"});
   }

   // ---- BEGUN AGAIN by the same admin session, for the same account,
   // with a fresh touch (the grant signs once; a push may have failed):
   // the proof that came back is good again, for one more signature.
   CHECK(begin("prod", state, f.touch(session2, u), theirs).status == HttpStatus::conflict);
   REQUIRE(begin("prod", state, f.touch(session, u), mine).status == HttpStatus::noContent);
   CHECK(pendingStatus(f, "prod", state) == HttpStatus::noContent);
   take(complete(good, mine));
   CHECK(complete(good, mine).status == HttpStatus::gone);

   // ---- THE GRANT IS THE VAULT'S, AND GOES WITH A LOCK. (The fault: a
   // row that outlives its grant answered as anything but "touch again".)
   REQUIRE(begin("prod", state, f.touch(session, u), mine).status == HttpStatus::noContent);
   REQUIRE(f.post("/vault/lock", "", mine).status == HttpStatus::ok);
   CHECK(complete(good, mine).status != HttpStatus::ok);
}

// A BROWSER REACHES THE VAULT'S METHODS BY THE NAMES x-admin FORWARDS, and
// the two of a grant are not among them: the service makes a grant in its
// own handler and redeems it in its own (VAULT.md, section 7).
TEST_CASE("x-admin vault: a grant is not made or redeemed by a browser's request")
{
   Fixture f{Fixture::production};
   f.start(password);
   REQUIRE(f.enroll().status == HttpStatus::ok);
   const auto u         = secretOf(0x41);
   auto [made, session] = f.vaultSignIn(u);
   REQUIRE(made == "made");
   const std::vector<HttpHeader> mine{remote, cookie(session)};
   REQUIRE(f.post("/vault/account-key", R"({"label":"node.account.producer"})", mine).status ==
           HttpStatus::ok);
   const std::string digest = b64(std::string(32, '\x5a'));
   // (The fault: either name added to what /vault/<method> forwards: a
   // page, or anything that can make the admin's browser ask, having the
   // producer account's key sign a digest of its choosing under a grant,
   // or making a grant for itself.)
   for (std::string method : {"grant-signature", "sign-granted"})
   {
      INFO(method);
      for (const auto& body :
           {std::format(R"({{"label":"node.account.producer","value":"{}","touch":{}}})", digest,
                        f.touch(session, u)),
            std::format(R"({{"label":"node.account.producer","touch":{}}})", f.touch(session, u)),
            std::format(R"({{"label":"node.account.producer","value":"{}"}})", digest),
            std::string{}})
      {
         auto reply = f.post("/vault/" + method, body, mine);
         INFO(text(reply));
         CHECK(reply.status == HttpStatus::notFound);
      }
      CHECK(f.send("GET", "/vault/" + method, "", mine).status == HttpStatus::notFound);
   }
   // (And a name that is forwarded is answered: the check above is not of
   // a route that answers nothing.)
   CHECK(f.post("/vault/sign-as-accounts",
                std::format(R"({{"label":"node.account.producer","value":"{}","touch":{}}})", digest,
                            f.touch(session, u)),
                mine)
             .status == HttpStatus::ok);
   // The same on a test node, whose vault asks for no touch
   Fixture test;
   test.start("");
   REQUIRE(test.post("/vault/account-key", R"({"label":"node.account.producer"})").status ==
           HttpStatus::ok);
   for (std::string method : {"grant-signature", "sign-granted"})
      CHECK(test.post("/vault/" + method,
                      std::format(R"({{"label":"node.account.producer","value":"{}"}})", digest))
                .status == HttpStatus::notFound);
}

// ------------------------------------------------------------ the node's vault

TEST_CASE("node vault: the request and the reply are packed as the vault module packs them")
{
   // rust/node/psinode-vault/src/tests.rs, VECTOR_REQUEST and VECTOR_NO_VAULT
   // (doc/consensus/host-api.md, section 17)
   NodeVault::Request request{.method = "spki", .name = "host"};
   auto               packed = psio::to_pssz(request);
   CHECK(hex(std::string_view{packed.data(), packed.size()}) ==
         "1c0000001c00000020000000240000002400000024000000240000002400000073706b69686f7374");
   auto noVault = unhex(
       "11000000110000002b0000002b0000002b0000000001746865206e6f646520686173206e6f207661756c7420"
       "796574");
   auto reply = psio::from_pssz<NodeVault::Reply>(std::span<const char>{
       reinterpret_cast<const char*>(noVault.data()), noVault.size()});
   CHECK(reply.error == std::optional<std::string>{"the node has no vault yet"});
   CHECK(reply.text.empty());
   CHECK(reply.bytes.empty());
   CHECK(reply.file.empty());
   CHECK(!reply.flag);
   auto again = psio::to_pssz(reply);
   CHECK(hex(std::string_view{again.data(), again.size()}) == hex(noVault));

   // Every member, both ways
   NodeVault::Request full{.method     = "unlock",
                           .name       = "admin",
                           .passphrase = "6162",
                           .text       = "t",
                           .bytes      = {1, 2},
                           .file       = {3},
                           .entropy    = {4, 5, 6}};
   auto               wire = psio::to_pssz(full);
   auto               back = psio::from_pssz<NodeVault::Request>(std::span<const char>{wire});
   CHECK(back.method == "unlock");
   CHECK(back.name == "admin");
   CHECK(back.passphrase == "6162");
   CHECK(back.text == "t");
   CHECK(back.bytes == std::vector<char>{1, 2});
   CHECK(back.file == std::vector<char>{3});
   CHECK(back.entropy == std::vector<char>{4, 5, 6});
}

TEST_CASE("node vault: the test's box is the page's and the node's")
{
   // The vectors of ui/test/vault-box.test.mjs and of the node's crate
   // (tests.rs, `the_pages_vectors`)
   CHECK(hex(secretOf(0x66)) == "32f8c80765f8ad5cf66a3324b1f95747ec963a95e85f4e0367e1433a0c0cb97e");
   std::array<unsigned char, 32> alice, seed, nonce;
   std::array<unsigned char, 12> iv;
   alice.fill(0x11);
   seed.fill(0x44);
   nonce.fill(0x77);
   iv.fill(0x55);
   auto node = p256().publicOf(vaultbox::deriveKey(alice, "psibase node vault admin v1"));
   auto box  = vaultbox::sealBox(p256(), vaultbox::deriveKey(seed, "test sender"), iv, node, nonce,
                                 "psibase node vault unlock box v1", alice);
   CHECK(hex(box) ==
         "0403b588663e16340730051fce129f4835912f6559ff97a6840902638989fd7afd30c57ccc648c3818421a51"
         "84c70596ea6b5e9e1dbfb81aed62dd610d2223694d55555555555555555555555598fbcc1e136dc53f9e9310"
         "51669f69489924c0cbbf19eb5f0e713893108e9b0ebc45c3fc8b0e95dc9e53b0ce08ca4770");
}

TEST_CASE("x-admin vault: a sign-in with the passkey unlocks the node's vault")
{
   Fixture f{Fixture::production};
   f.start(password);
   const auto secret = secretOf(0x21);

   // An enrolment whose passkey gave the page no secret at its making
   // (no box): the vault is not asked, and the answer says nothing of it
   std::string enrolledSession;
   {
      auto reply = f.enroll();
      INFO(text(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      CHECK(text(reply) == R"({"signedIn":true})");
      enrolledSession = cookieOf(reply);
   }
   {
      auto view = f.vault({remote, cookie(enrolledSession)});
      CHECK(view.state() == "none");
      CHECK(view.admins() == 0);
      CHECK(view.mine() == std::pair{hex(f.passkey.id), std::string{"unknown"}});
      // The node has no vault: this passkey's next sign-in makes it
      CHECK(view.canUnlock());
      CHECK(view.json.find("why")->is_null());
   }

   // The sign-in's challenge carries the vault's: a key of the node's and
   // a nonce, new each time
   auto first  = f.vaultBegin();
   auto second = f.vaultBegin();
   REQUIRE(first.vault.has_value());
   REQUIRE(second.vault.has_value());
   CHECK(rawBytes(first.vault->publicKey).size() == 65);
   CHECK(rawBytes(first.vault->publicKey)[0] == 0x04);
   CHECK(rawBytes(first.vault->nonce).size() == 32);
   CHECK(first.vault->nonce != second.vault->nonce);
   CHECK(first.vault->publicKey != second.vault->publicKey);
   {
      // The record of the sign-in's challenge holds the nonce
      auto row = XAdmin{}.open<AdminChallengeTable>().get(first.challenge);
      REQUIRE(row.has_value());
      CHECK(b64(std::string_view{row->vaultNonce.data(), row->vaultNonce.size()}) ==
            first.vault->nonce);
   }

   // A box for one sign-in is no good with another: the nonce is the one
   // kept with the challenge that was signed, whatever the page sends
   {
      auto reply = f.vaultFinish(first.challenge, boxTo(*second.vault, secret));
      auto said  = as<VaultSignedIn>(reply);
      CHECK(said.vault == theOneSentence);
      // ... and the admin is signed in all the same
      CHECK(said.signedIn);
      auto session = cookieOf(reply);
      REQUIRE(session.size() == 43);
      CHECK(f.state({cookie(session)}).signedIn);
      CHECK(f.send("GET", "/config", "", {remote, cookie(session)}).status == HttpStatus::ok);
      CHECK(f.vault({remote, cookie(session)}).state() == "none");
   }

   // The first admin's first sign-in makes the vault
   std::string session;
   {
      auto box   = boxTo(*second.vault, secret);
      auto reply = f.vaultFinish(second.challenge, box);
      CHECK(as<VaultSignedIn>(reply).vault == "made");
      session = cookieOf(reply);
      REQUIRE(session.size() == 43);
      // Once: the challenge is gone, and the vault's with it
      CHECK(f.vaultFinish(second.challenge, box).status == HttpStatus::forbidden);
   }
   {
      auto view = f.vault({remote, cookie(session)});
      CHECK(view.state() == "unlocked");
      CHECK(view.admins() == 1);
      // The credential that was handed to the vault is the one whose
      // assertion was verified, under the name it was enrolled with
      CHECK(view.admin(f.passkey.id) == "sealed");
      CHECK(view.mine() == std::pair{hex(f.passkey.id), std::string{"sealed"}});
      CHECK(view.canUnlock());
      CHECK(view.json.find("keys")->as_array());
      // A vault that a passkey unlocked (and one that does not say)
      REQUIRE(view.json.find("development"));
      REQUIRE(view.json.find("development")->as_bool());
      CHECK(!*view.json.find("development")->as_bool());
      CHECK(view.json.find("secrets")->as_array());
   }

   // A passkey that gave the page no secret: signed in, and told so
   {
      auto [said, cookieValue] = f.vaultSignIn(std::nullopt);
      CHECK(said == "no-prf");
      CHECK(f.state({cookie(cookieValue)}).signedIn);
   }

   // Locked: a sign-in unlocks it again
   {
      auto reply = f.post("/vault/lock", "", {remote, cookie(session)});
      INFO(text(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      CHECK(f.vault({remote, cookie(session)}).state() == "locked");
      // Without the secret it stays locked
      CHECK(f.vaultSignIn(std::nullopt).first == "no-prf");
      CHECK(f.vault({remote, cookie(session)}).state() == "locked");
      // Another secret than the one the vault was made with
      CHECK(f.vaultSignIn(secretOf(0x22)).first == theOneSentence);
      CHECK(f.vault({remote, cookie(session)}).state() == "locked");
      // Not a box at all
      {
         auto begin = f.vaultBegin();
         auto reply = f.vaultFinish(begin.challenge, b64(std::string(125, '\x04')));
         CHECK(as<VaultSignedIn>(reply).vault == theOneSentence);
         CHECK(cookieOf(reply).size() == 43);
      }
      CHECK(f.vault({remote, cookie(session)}).state() == "locked");
      CHECK(f.vaultSignIn(secret).first == "unlocked");
      CHECK(f.vault({remote, cookie(session)}).state() == "unlocked");
   }

   // A box that is not base64url, or too long to be one: not a sign-in
   {
      auto begin = f.vaultBegin();
      CHECK(f.vaultFinish(begin.challenge, std::string("not base64url!")).status ==
            HttpStatus::forbidden);
      begin = f.vaultBegin();
      CHECK(f.vaultFinish(begin.challenge, b64(std::string(257, 'x'))).status ==
            HttpStatus::forbidden);
   }

   // The state is any admin's to read; the rest is a passkey session's
   // from the admin host's own pages
   CHECK(f.send("GET", "/vault", "", {remote}).status == HttpStatus::unauthorized);
   CHECK(f.send("POST", "/vault/lock", "", {remote}).status == HttpStatus::unauthorized);
   CHECK(f.send("GET", "/vault/lock", "", {remote, cookie(session)}).status ==
         HttpStatus::methodNotAllowed);
   CHECK(f.send("POST", "/vault", "", {remote, cookie(session), {"Origin", ownOrigin}}).status ==
         HttpStatus::methodNotAllowed);
   CHECK(f.send("GET", "/vault/keys", "", {remote, cookie(session)}).status ==
         HttpStatus::notFound);
   for (std::string path : {"/vault/lock", "/vault/challenge"})
   {
      INFO(path);
      // The cookie, from a page that is not the admin host's
      for (std::string origin : {"https://evil.psibase.io", "https://psibase.io", "null", ""})
      {
         std::vector<HttpHeader> headers{remote, cookie(session)};
         if (!origin.empty())
            headers.push_back({"Origin", origin});
         else
            headers.push_back(noBrowser);
         auto status = f.send("POST", path, "", headers).status;
         CHECK((status == HttpStatus::unauthorized || status == HttpStatus::forbidden));
      }
      // The node's own socket is nobody on a node that is not a test node
      CHECK(f.send("POST", path, "", {{"Origin", ownOrigin}}).status == HttpStatus::unauthorized);
   }
   CHECK(f.vault({remote, cookie(session)}).state() == "unlocked");

   // The reset argument would leave the vault with no passkey that opens
   // it: the node does not start with it, and nothing is forgotten
   {
      auto error = f.startListening(password, "[]", true);
      REQUIRE(error.has_value());
      CHECK(error->find("--admin-reset-passkey would leave the node's vault with no passkey that "
                        "opens it: its keys and secrets would be lost. Sign in with a passkey that "
                        "unlocks the vault and add the new one from there.") != std::string::npos);
      CHECK(f.state({cookie(session)}).enrolled);
      CHECK(f.state({cookie(session)}).signedIn);
      CHECK(f.vault({remote, cookie(session)}).admins() == 1);
      // ... locked or unlocked
      REQUIRE(f.post("/vault/lock", "", {remote, cookie(session)}).status == HttpStatus::ok);
      CHECK(f.startListening(password, "[]", true).has_value());
      CHECK(f.state().enrolled);
      // Without the argument the node starts as it did
      f.start(password);
      CHECK(f.vaultSignIn(secret).first == "unlocked");
   }
   // By the socket: nothing, on a node that is not a test node
   CHECK(f.send("GET", "/vault").status == HttpStatus::unauthorized);
}

TEST_CASE("x-admin vault: a second passkey waits until a passkey that unlocks the vault approves it")
{
   Fixture f{Fixture::production};
   f.start(password);
   REQUIRE(f.enroll().status == HttpStatus::ok);
   const Passkey alice   = f.passkey;
   const auto    uAlice  = secretOf(0x31);
   Passkey       bob;
   bob.id                = "credential-two";
   const auto    uBob    = secretOf(0x32);

   auto [made, aliceSession] = f.vaultSignIn(uAlice);
   REQUIRE(made == "made");

   // Another passkey is the node's admin passkey: its sign-in is recorded
   // by the vault and unlocks nothing
   f.enrolled(bob);
   auto [waiting, bobSession] = f.vaultSignIn(uBob);
   CHECK(waiting == "waiting");
   {
      auto view = f.vault({remote, cookie(bobSession)});
      CHECK(view.state() == "unlocked");
      CHECK(view.admins() == 2);
      CHECK(view.admin(alice.id) == "sealed");
      CHECK(view.admin(bob.id) == "waiting");
      CHECK(view.mine() == std::pair{hex(bob.id), std::string{"waiting"}});
      CHECK(!view.canUnlock());
      CHECK(view.why().starts_with("This passkey is waiting"));
   }
   // ... also on a locked vault: it stays locked
   REQUIRE(f.post("/vault/lock", "", {remote, cookie(aliceSession)}).status == HttpStatus::ok);
   CHECK(f.vaultSignIn(uBob).first == "waiting");
   CHECK(f.vault({remote, cookie(bobSession)}).state() == "locked");
   f.enrolled(alice);
   CHECK(f.vaultSignIn(uAlice).first == "unlocked");

   auto refusal = [](const HttpReply& reply, HttpStatus status)
   {
      INFO(text(reply));
      CHECK(reply.status == status);
      return as<Refusal>(HttpReply{.status = HttpStatus::ok, .body = reply.body}).error;
   };
   auto standing = [&] {
      auto view = f.vault({remote, cookie(aliceSession)});
      return std::pair{view.admin(alice.id), view.admin(bob.id)};
   };
   const auto before = std::pair{std::string{"sealed"}, std::string{"waiting"}};
   // A removed passkey is let back in two steps (the vault's rule): an
   // admin approves it, which only lets it ask again; its next sign-in
   // waits (and is approved like any other).
   auto readmit = [&] {
      REQUIRE(f.change("approve", aliceSession, bob.id, f.touch(aliceSession, uAlice)).status ==
              HttpStatus::ok);
      f.enrolled(bob);
      CHECK(f.vaultSignIn(uBob).first == "waiting");
      f.enrolled(alice);
   };

   // A waiting passkey's session administers nothing: x-admin's own wall,
   // whatever it names and whatever its touch is
   for (std::string what : {"approve", "remove-admin"})
      for (const std::string& other : {bob.id, alice.id})
      {
         INFO(what << " " << other);
         CHECK(refusal(f.change(what, bobSession, other, f.touch(bobSession, uBob)),
                       HttpStatus::forbidden)
                   .starts_with("This session's passkey does not unlock the node's vault"));
         CHECK(standing() == before);
      }

   // From a page that is not the admin host's
   {
      auto body = std::format(R"({{"credential":"{}","touch":{}}})", hex(bob.id),
                              f.touch(aliceSession, uAlice));
      for (std::string origin : {"https://evil.psibase.io", "https://x-peers.psibase.io", "null", ""})
      {
         std::vector<HttpHeader> headers{remote, cookie(aliceSession)};
         if (!origin.empty())
            headers.push_back({"Origin", origin});
         else
            headers.push_back(noBrowser);
         for (std::string path : {"/vault/approve", "/vault/remove-admin"})
         {
            auto status = f.send("POST", path, body, headers).status;
            CHECK((status == HttpStatus::unauthorized || status == HttpStatus::forbidden));
         }
         CHECK(standing() == before);
      }
      // (The touch in that body was never handed to the vault: it is still good.)
      REQUIRE(f.post("/vault/approve", body, {remote, cookie(aliceSession)}).status ==
              HttpStatus::ok);
      CHECK(standing() == std::pair{std::string{"sealed"}, std::string{"sealed"}});
      // Bob is taken out again for what follows
      REQUIRE(f.change("remove-admin", aliceSession, bob.id, f.touch(aliceSession, uAlice)).status ==
              HttpStatus::ok);
      CHECK(f.vault({remote, cookie(aliceSession)}).admins() == 1);
      // A passkey that was removed is refused, and leaves no request to
      // approve
      f.enrolled(bob);
      CHECK(f.vaultSignIn(uBob).first == "this passkey was removed from the node's vault");
      f.enrolled(alice);
      CHECK(f.vault({remote, cookie(aliceSession)}).admins() == 1);
      readmit();
      CHECK(standing() == before);
   }

   // A body that says who is acting, or anything else beside the other
   // passkey and the touch: refused before the vault is asked
   {
      auto touch = f.touch(aliceSession, uAlice);
      for (std::string body :
           {std::format(R"({{"credential":"{}","touch":{},"acting":"{}"}})", hex(bob.id), touch,
                        hex(alice.id)),
            std::format(R"({{"credential":"{}","touch":{},"passphrase":"{}"}})", hex(bob.id), touch,
                        hex(alice.id)),
            std::format(R"({{"credential":"{}","touch":{{"nonce":"x","box":"y","credential":"{}"}}}})",
                        hex(bob.id), hex(alice.id)),
            std::format(R"({{"credential":"{}"}})", hex(bob.id)),
            std::format(R"({{"credential":"{}","touch":{}}})", b64(bob.id), touch),
            std::format(R"({{"credential":"","touch":{}}})", touch), std::string("{}"),
            std::string("[]"), std::string(3000, ' ')})
      {
         INFO(body);
         for (std::string path : {"/vault/approve", "/vault/remove-admin"})
            CHECK(f.post(path, body, {remote, cookie(aliceSession)}).status ==
                  HttpStatus::badRequest);
      }
      CHECK(standing() == before);
      // (That touch was not spent either.)
      CHECK(f.change("approve", aliceSession, bob.id, touch).status == HttpStatus::ok);
      REQUIRE(f.change("remove-admin", aliceSession, bob.id, f.touch(aliceSession, uAlice)).status ==
              HttpStatus::ok);
      readmit();
      CHECK(standing() == before);
   }

   // One kind of challenge is not taken for the other: the challenge of
   // a sign-in is no touch
   {
      auto begin = f.vaultBegin();
      auto touch = std::format(R"({{"nonce":"{}","box":"{}"}})", begin.vault->nonce,
                               boxTo(*begin.vault, uAlice));
      CHECK(refusal(f.change("approve", aliceSession, bob.id, touch), HttpStatus::forbidden) ==
            "the sign-in took too long; try again");
      CHECK(standing() == before);
   }

   // Who is acting is the session's passkey, and the vault is handed that
   // one: Alice's session with a touch of Bob's passkey is Alice's
   // passkey failing to prove itself
   CHECK(refusal(f.change("approve", aliceSession, bob.id, f.touch(aliceSession, uBob)),
                 HttpStatus::forbidden) == theOneSentence);
   CHECK(standing() == before);
   // A box that is none
   {
      auto challenge = as<TouchChallenge>(
          f.post("/vault/challenge", "", {remote, cookie(aliceSession)}));
      CHECK(challenge.credentialId == b64(alice.id));
      auto forged = std::format(R"({{"nonce":"{}","box":"{}"}})", challenge.nonce,
                                b64(std::string(125, '\x04')));
      CHECK(refusal(f.change("approve", aliceSession, bob.id, forged), HttpStatus::forbidden) ==
            theOneSentence);
      CHECK(standing() == before);
   }
   // Approving yourself: the vault's own answer
   CHECK(refusal(f.change("approve", aliceSession, alice.id, f.touch(aliceSession, uAlice)),
                 HttpStatus::forbidden) == "that passkey unlocks the vault already");
   // A passkey the vault has never seen
   CHECK(refusal(f.change("approve", aliceSession, "credential-three",
                          f.touch(aliceSession, uAlice)),
                 HttpStatus::forbidden) == "no such passkey is waiting");

   // The real thing, and then the same touch again
   {
      auto touch = f.touch(aliceSession, uAlice);
      auto reply = f.change("approve", aliceSession, bob.id, touch);
      INFO(text(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      CHECK(standing() == std::pair{std::string{"sealed"}, std::string{"sealed"}});
      CHECK(refusal(f.change("remove-admin", aliceSession, bob.id, touch),
                    HttpStatus::forbidden) == "the sign-in took too long; try again");
      CHECK(standing() == std::pair{std::string{"sealed"}, std::string{"sealed"}});
   }

   // Bob's passkey unlocks the vault now, and administers it
   f.enrolled(bob);
   REQUIRE(f.post("/vault/lock", "", {remote, cookie(bobSession)}).status == HttpStatus::ok);
   {
      auto [said, session] = f.vaultSignIn(uBob);
      CHECK(said == "unlocked");
      bobSession = session;
   }
   {
      auto view = f.vault({remote, cookie(bobSession)});
      CHECK(view.state() == "unlocked");
      CHECK(view.mine() == std::pair{hex(bob.id), std::string{"sealed"}});
      CHECK(view.canUnlock());
   }
   // He takes Alice's copy away: her passkey is a new one to the vault
   REQUIRE(f.change("remove-admin", bobSession, alice.id, f.touch(bobSession, uBob)).status ==
           HttpStatus::ok);
   CHECK(standing() == std::pair{std::string{}, std::string{"sealed"}});
   // ... and her session, still an admin's, no longer administers the vault
   CHECK(refusal(f.change("remove-admin", aliceSession, bob.id, f.touch(aliceSession, uAlice)),
                 HttpStatus::forbidden)
             .starts_with("This session's passkey does not unlock the node's vault"));
   // The last copy stays
   CHECK(refusal(f.change("remove-admin", bobSession, bob.id, f.touch(bobSession, uBob)),
                 HttpStatus::forbidden) == "this is the only passkey that unlocks the vault");
   CHECK(standing() == std::pair{std::string{}, std::string{"sealed"}});
}

TEST_CASE("x-admin vault: a chain account appointed as admin reads the vault's state and nothing more")
{
   // (A chain of a node nobody signed in to: the vault is the passkey's to make.)
   DefaultTestChain chain{DefaultTestChain::defaultPackages(), false, {}, true, false};
   Fixture          f(chain);
   f.setPassword(password);
   REQUIRE(cookieOf(f.enroll()).size() == 43);
   const auto secret = secretOf(0x41);
   auto [made, session] = f.vaultSignIn(secret);
   REQUIRE(made == "made");

   auto alice = chain.addAccount("alice");
   REQUIRE(f.send("POST", "/admin_accounts", R"({"account":"alice","admin":true})",
                  {remote, cookie(session), {"Origin", ownOrigin}})
               .status == HttpStatus::ok);
   auto             aliceToken = chain.login(alice, SystemService::Accounts::service);
   const HttpHeader byCookie{"Cookie", "__Host-SESSION=" + aliceToken};
   const HttpHeader byBearer{"Authorization", "Bearer " + aliceToken};

   for (const auto& by : {byCookie, byBearer})
   {
      INFO(by.name);
      {
         // (The account's cookie, as its bearer token does not, needs the
         // request to be the admin page's own.)
         auto view = f.vault({remote, by, {"Origin", ownOrigin}});
         CHECK(view.state() == "unlocked");
         CHECK(view.admin(f.passkey.id) == "sealed");
         CHECK(view.mine().first.empty());
         CHECK(!view.canUnlock());
         CHECK(view.why().starts_with("This session is not an admin passkey's"));
      }
      // A touch that would be good in a passkey's session
      auto body = std::format(R"({{"credential":"{}","touch":{}}})", hex(f.passkey.id),
                              f.touch(session, secret));
      for (std::string path :
           {"/vault/lock", "/vault/challenge", "/vault/approve", "/vault/remove-admin"})
      {
         INFO(path);
         auto reply = f.send("POST", path, body, {remote, by, {"Origin", ownOrigin}});
         INFO(text(reply));
         CHECK(reply.status == HttpStatus::forbidden);
         CHECK(as<Refusal>(HttpReply{.status = HttpStatus::ok, .body = reply.body})
                   .error.starts_with("Only a session of an admin passkey"));
      }
      // Nothing was asked of the vault: unlocked still, the same admins
      auto view = f.vault({remote, cookie(session)});
      CHECK(view.state() == "unlocked");
      CHECK(view.admins() == 1);
   }
   // The account's session and a passkey's cookie together: the passkey's
   // session is what administers the vault
   CHECK(f.post("/vault/lock", "", {remote, byBearer, cookie(session)}).status == HttpStatus::ok);
   CHECK(f.vault({remote, byBearer}).state() == "locked");
}

TEST_CASE("x-admin vault: a passkey that gives its secret when it is made unlocks the vault with the enrolment, in one touch")
{
   Fixture f{Fixture::production};
   f.start(password);
   const auto secret = secretOf(0x61);

   // The enrolment's challenge carries a challenge of the vault's, as a
   // sign-in's does
   auto begin = as<VaultSignInChallenge>(f.enrollBegin());
   REQUIRE(begin.vault.has_value());
   CHECK(rawBytes(begin.vault->publicKey).size() == 65);
   CHECK(rawBytes(begin.vault->nonce).size() == 32);
   auto finish = [&](const std::string& challenge, const std::string& box)
   {
      auto client = clientData("webauthn.create", challenge, ownOrigin);
      return f.post(
          "/admin-login/enroll/finish",
          std::format(R"({{"challenge":"{}","credentialId":"{}","clientDataJSON":"{}",)"
                      R"("authenticatorData":"{}","publicKey":"{}","algorithm":-7,"box":"{}"}})",
                      challenge, b64(f.passkey.id), b64(client), b64(authData(adminHost, 0x45)),
                      b64(f.passkey.pub.data), box));
   };
   // A box that is not base64url: not an enrolment, and nothing is enrolled
   {
      auto other = as<VaultSignInChallenge>(f.enrollBegin());
      CHECK(finish(other.challenge, "not base64url!").status == HttpStatus::badRequest);
      CHECK(!f.state().enrolled);
   }
   auto reply = finish(begin.challenge, boxTo(*begin.vault, secret));
   auto said  = as<VaultSignedIn>(reply);
   CHECK(said.signedIn);
   CHECK(said.vault == "made");
   auto session = cookieOf(reply);
   REQUIRE(session.size() == 43);
   {
      auto view = f.vault({remote, cookie(session)});
      CHECK(view.state() == "unlocked");
      CHECK(view.admin(f.passkey.id) == "sealed");
      CHECK(view.mine() == std::pair{hex(f.passkey.id), std::string{"sealed"}});
   }
   // The same passkey's sign-in unlocks it afterwards
   REQUIRE(f.post("/vault/lock", "", {remote, cookie(session)}).status == HttpStatus::ok);
   CHECK(f.vaultSignIn(secret).first == "unlocked");
}

TEST_CASE("x-admin vault: an enrolment the vault refuses still enrols, and says what the vault said")
{
   Fixture f{Fixture::production};
   f.start(password);
   auto begin  = as<VaultSignInChallenge>(f.enrollBegin());
   auto client = clientData("webauthn.create", begin.challenge, ownOrigin);
   auto reply  = f.post(
       "/admin-login/enroll/finish",
       std::format(R"({{"challenge":"{}","credentialId":"{}","clientDataJSON":"{}",)"
                   R"("authenticatorData":"{}","publicKey":"{}","algorithm":-7,"box":"{}"}})",
                   begin.challenge, b64(f.passkey.id), b64(client), b64(authData(adminHost, 0x45)),
                   b64(f.passkey.pub.data), b64(std::string(125, '\x04'))));
   auto said = as<VaultSignedIn>(reply);
   CHECK(said.signedIn);
   CHECK(said.vault == theOneSentence);
   CHECK(f.state({cookie(cookieOf(reply))}).signedIn);
   CHECK(f.vault({remote, cookie(cookieOf(reply))}).state() == "none");
}

namespace
{
   // The names of the vault's secrets, as its view lists them
   std::vector<std::string> secretsOf(const psio::json_value& view)
   {
      std::vector<std::string> names;
      if (auto* list = view.find("secrets"); list && list->as_array())
         for (const auto& entry : *list->as_array())
            if (entry.as_string())
               names.push_back(*entry.as_string());
      return names;
   }
}  // namespace

TEST_CASE("x-admin vault: a service's secret is set and removed with a touch of the passkey, and is never said back")
{
   Fixture f{Fixture::production};
   f.start(password);
   REQUIRE(f.enroll().status == HttpStatus::ok);
   const auto u              = secretOf(0x41);
   auto [made, session]      = f.vaultSignIn(u);
   REQUIRE(made == "made");
   const std::vector<HttpHeader> mine{remote, cookie(session)};
   const std::string             value = "the-client-secret-that-is-typed";
   auto                          set   = [&](const std::string& touch)
   {
      return f.post("/vault/set-secret",
                    std::format(R"({{"label":"x-signup.github","value":"{}","touch":{}}})", value,
                                touch),
                    mine);
   };
   auto names = [&] { return secretsOf(f.vault(mine).json); };

   // WITHOUT A TOUCH NOTHING IS SET. (The fault: the session alone taken
   // for the admin's presence.)
   CHECK(f.post("/vault/set-secret", R"({"label":"x-signup.github","value":"v"})", mine).status ==
         HttpStatus::badRequest);
   CHECK(names().empty());
   // A touch that is another passkey's secret: the vault's own refusal.
   // (The fault: x-admin's word taken for a touch; any box accepted.)
   {
      auto reply = set(f.touch(session, secretOf(0x42)));
      CHECK(reply.status == HttpStatus::forbidden);
      CHECK(text(reply).find(value) == std::string::npos);
      CHECK(names().empty());
   }
   // Nobody without the passkey's session: not the socket, not a token
   CHECK(f.send("POST", "/vault/set-secret", R"({"label":"x-signup.github","value":"v"})",
                {{"Origin", ownOrigin}})
             .status == HttpStatus::unauthorized);

   // With this passkey's touch: set, listed by name, and the value is in
   // no reply. (The fault: the value said back by the view.)
   {
      auto touch = f.touch(session, u);
      auto reply = set(touch);
      INFO(text(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      CHECK(text(reply).find(value) == std::string::npos);
      CHECK(names() == std::vector<std::string>{"x-signup.github"});
      CHECK(text(f.send("GET", "/vault", "", mine)).find(value) == std::string::npos);
      // A touch is good once. (The fault: a touch replayed for a second change.)
      CHECK(f.post("/vault/remove-secret",
                   std::format(R"({{"label":"x-signup.github","touch":{}}})", touch), mine)
                .status == HttpStatus::forbidden);
      CHECK(names() == std::vector<std::string>{"x-signup.github"});
   }
   // A name that is not one, a value with a removal, more members than asked
   CHECK(f.post("/vault/set-secret",
                std::format(R"({{"label":"","value":"v","touch":{}}})", f.touch(session, u)), mine)
             .status == HttpStatus::badRequest);
   CHECK(f.post("/vault/remove-secret",
                std::format(R"({{"label":"x-signup.github","value":"v","touch":{}}})",
                            f.touch(session, u)),
                mine)
             .status == HttpStatus::badRequest);

   // Removed with a touch of its own
   {
      auto reply = f.post("/vault/remove-secret",
                          std::format(R"({{"label":"x-signup.github","touch":{}}})",
                                      f.touch(session, u)),
                          mine);
      INFO(text(reply));
      CHECK(reply.status == HttpStatus::ok);
      CHECK(names().empty());
   }

   // THE PRODUCER ACCOUNT'S KEY: a public key, with no touch, for the
   // passkey's session; the same each time; and not the socket's to ask.
   {
      auto ask = [&](const std::vector<HttpHeader>& headers)
      { return f.post("/vault/account-key", R"({"label":"node.account.producer"})", headers); };
      auto first = ask(mine);
      INFO(text(first));
      REQUIRE(first.status == HttpStatus::ok);
      CHECK(text(ask(mine)) == text(first));
      CHECK(f.post("/vault/account-key", R"({"label":"node.block-signing"})", mine).status ==
            HttpStatus::forbidden);
      CHECK(f.send("POST", "/vault/account-key", R"({"label":"node.account.producer"})",
                   {{"Origin", ownOrigin}})
                .status == HttpStatus::unauthorized);
   }

   // A SIGNATURE AS THE PRODUCER'S ACCOUNT: a transaction's digest, signed
   // by that key after a touch, and only then; a block key or a service's
   // key is not one that signs for an account. (The faults: a signature
   // given to a session with no touch; any key of the vault signing a
   // transaction, the block-signing key among them.)
   {
      const std::string digest = b64(std::string(32, '\x5a'));
      auto              sign   = [&](const std::string& label, const std::string& touch)
      {
         return f.post("/vault/sign-as-accounts",
                       std::format(R"({{"label":"{}","value":"{}"{}}})", label, digest,
                                   touch.empty() ? "" : ",\"touch\":" + touch),
                       mine);
      };
      CHECK(sign("node.account.producer", "").status == HttpStatus::badRequest);
      CHECK(sign("node.account.producer", f.touch(session, secretOf(0x42))).status ==
            HttpStatus::forbidden);
      CHECK(sign("node.block-signing", f.touch(session, u)).status == HttpStatus::forbidden);
      CHECK(sign("x-signup.inviter", f.touch(session, u)).status == HttpStatus::forbidden);
      auto reply = sign("node.account.producer", f.touch(session, u));
      INFO(text(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      auto  answer     = psio::from_ijson<psio::json_value>(text(reply));
      auto* signatures = answer.find("signatures");
      REQUIRE(signatures);
      REQUIRE(signatures->as_array());
      REQUIRE(signatures->as_array()->size() == 1);
      // r and s: 64 bytes, base64url without padding
      CHECK(signatures->as_array()->front().as_string()->size() == 86);
      // A digest that is not 32 bytes is no transaction's
      CHECK(f.post("/vault/sign-as-accounts",
                   std::format(R"({{"label":"node.account.producer","value":"{}","touch":{}}})",
                               b64("short"), f.touch(session, u)),
                   mine)
                .status == HttpStatus::badRequest);
   }
}

TEST_CASE("x-admin vault: on a test node a secret is set by the node's admin, with no touch")
{
   Fixture f;
   f.start("");
   auto reply = f.send("POST", "/vault/set-secret", R"({"label":"x-signup.github","value":"v"})");
   INFO(text(reply));
   REQUIRE(reply.status == HttpStatus::ok);
   CHECK(text(reply).find("\"v\"") == std::string::npos);
   CHECK(secretsOf(psio::from_ijson<psio::json_value>(text(reply))) ==
         std::vector<std::string>{"x-signup.github"});
   // Not a forwarded request's, there either
   CHECK(f.send("POST", "/vault/remove-secret", R"({"label":"x-signup.github"})", {remote}).status ==
         HttpStatus::unauthorized);
   CHECK(f.send("POST", "/vault/remove-secret", R"({"label":"x-signup.github"})").status ==
         HttpStatus::ok);
}

// ---------------------------------------------------------------------------
// AN ADMIN WHO IS A SECRET KEY (gofractally/psibase#3019).

TEST_CASE("x-admin key: what this test makes from a secret key is the one definition's")
{
   // The file is written by the test `admin_key_vectors` of the node's
   // vault crate and read by the admin page's test and the node's. What
   // the cases below sign with is this test's own code: held here to the
   // same numbers, so that what x-admin takes from it, it takes from the
   // definition.
   auto        vectors = adminKeyVectors();
   const auto* labels  = vectors.find("labels");
   REQUIRE(labels);
   CHECK(vectorText(*labels, "signIn") == keySignInLabel);
   CHECK(vectorText(*labels, "proof") == keyProofLabel);
   CHECK(vectorText(*labels, "unlock") == "psibase node vault unlock v1");

   const auto* keys = vectors.find("keys");
   REQUIRE(keys);
   REQUIRE(keys->as_array());
   REQUIRE(keys->as_array()->size() >= 3);
   for (const auto& v : *keys->as_array())
   {
      INFO(vectorText(v, "name"));
      auto raw = unhex(vectorText(v, "key"));
      REQUIRE(raw.size() == 32);
      const AdminKey key{std::span<const unsigned char, 32>{raw.data(), 32}};
      // The unlock secret: what a passkey whose answer is these bytes gives
      CHECK(hex(key.unlock) == vectorText(v, "unlockSecret"));
      CHECK(hex(key.unlock) != vectorText(v, "key"));
      // The sign-in key's public half, as the node keeps it, and its hash
      CHECK(key.publicKey.size() == 91);
      CHECK(hex(key.publicKey) == vectorText(v, "publicKey"));
      CHECK(hex(key.identifier) == vectorText(v, "identifier"));
      // (The faults: the sign-in key made from the unlock secret, or the
      // 32 bytes used as the key themselves.)
      const auto* never = v.find("never");
      REQUIRE(never);
      CHECK(hex(key.publicKey) != vectorText(*never, "publicKeyIfMadeFromTheUnlockSecret"));
      const auto* asScalar = never->find("publicKeyIfTheKeyWereTheScalar");
      REQUIRE(asScalar);
      if (asScalar->as_string())
      {
         CHECK(hex(key.publicKey) != *asScalar->as_string());
      }
   }

   const auto* proofs = vectors.find("proofs");
   REQUIRE(proofs);
   REQUIRE(proofs->as_array());
   REQUIRE(proofs->as_array()->size() >= 5);
   std::size_t valid = 0;
   for (const auto& p : *proofs->as_array())
   {
      INFO(vectorText(p, "name"));
      auto box     = stringOf(unhex(vectorText(p, "box")));
      auto message = keyProofMessage(vectorText(p, "purpose"), vectorText(p, "host"), vectorText(p, "challenge"), box);
      // What is signed, byte for byte
      CHECK(hex(message) == vectorText(p, "message"));
      auto raw = unhex(vectorText(p, "key"));
      REQUIRE(raw.size() == 32);
      const AdminKey key{std::span<const unsigned char, 32>{raw.data(), 32}};
      auto           point  = unhex(hex(key.publicKey).substr(52));
      auto           digest = sha256(message.data(), message.size());
      // The definition's signature is good for the one message it was
      // made for: another purpose, host, challenge or box, and it is not
      bool        good = verifiesP256(point, digest, unhex(vectorText(p, "signature")));
      const auto* said = p.find("valid");
      REQUIRE(said);
      REQUIRE(said->as_bool());
      CHECK(good == *said->as_bool());
      valid += good ? 1 : 0;
      // ... and what this test signs with is good for its own
      CHECK(verifiesP256(point, digest,
                         unhex(hex(key.proof(vectorText(p, "purpose"), vectorText(p, "host"),
                                             vectorText(p, "challenge"), box)))));
   }
   CHECK(valid == 1);
}

TEST_CASE("x-admin key: a passkey admin's row is the row it was before an admin could be a key")
{
   // A node whose admin was enrolled before this has that row in its
   // database, and reads it with this code. (The fault: a member that
   // every row must have, which makes the row of before one that is no
   // longer read, and the node one that nobody signs in to.)
   const std::vector<char> id{'i', 'd'};
   const std::vector<char> spki(91, '\x04');
   auto                    before = psio::to_pssz(AdminRowBefore{id, spki, 7});
   auto now = psio::to_pssz(AdminPasskeyRow{.credentialId = id, .publicKey = spki, .created = 7});
   CHECK(hex(std::string_view{now.data(), now.size()}) ==
         hex(std::string_view{before.data(), before.size()}));
   auto read =
       psio::from_pssz<AdminPasskeyRow>(std::span<const char>{before.data(), before.size()});
   CHECK(read.credentialId == id);
   CHECK(read.publicKey == spki);
   CHECK(read.created == 7);
   // ... and it is a passkey's: it has no kind
   CHECK(!read.kind.has_value());
   // A key admin's row says so, and is read back as one
   auto ofKey  = psio::to_pssz(AdminPasskeyRow{
       .credentialId = id, .publicKey = spki, .created = 7, .kind = AdminPasskeyRow::key});
   auto readKey =
       psio::from_pssz<AdminPasskeyRow>(std::span<const char>{ofKey.data(), ofKey.size()});
   CHECK(readKey.kind == std::optional<std::uint8_t>{AdminPasskeyRow::key});
   CHECK(ofKey.size() > before.size());
}

TEST_CASE("x-admin key: the admin is set up as a secret key behind the one-time password, whose wrong tries count with the passkey's")
{
   Fixture f{Fixture::production};
   f.start(password);
   CHECK(f.state().armed);
   CHECK(!f.state().keyAdmin);
   const auto key   = AdminKey::of(0x21);
   const auto other = AdminKey::of(0x22);

   // Only the admin host's own pages, and only by POST
   {
      auto body = std::format(R"({{"password":"{}"}})", password);
      for (std::string path : {"/admin-login/key/enroll/begin", "/admin-login/key/enroll/finish",
                               "/admin-login/key/begin", "/admin-login/key/finish"})
      {
         INFO(path);
         CHECK(f.send("POST", path, body).status == HttpStatus::forbidden);
         CHECK(f.send("POST", path, body, {{"Origin", "https://psibase.io"}}).status ==
               HttpStatus::forbidden);
         CHECK(f.send("GET", path).status == HttpStatus::methodNotAllowed);
      }
      CHECK(f.send("GET", "/admin-login/key/nothing").status == HttpStatus::notFound);
   }
   CHECK(f.post("/admin-login/key/enroll/begin", "{}").status == HttpStatus::badRequest);
   CHECK(f.keyEnrollBegin(std::string(257, 'x')).status == HttpStatus::badRequest);

   // FIVE WRONG TRIES IN ALL, by either way of setting the admin up, and
   // not five for each. (The fault: a count of its own for the key's
   // route, which would give ten guesses at the one password.)
   {
      auto wrongByKey = [&] { return f.keyEnrollBegin("correct horse batterx").status; };
      auto wrongByPasskey = [&] { return f.enrollBegin("correct horse batterx").status; };
      CHECK(wrongByKey() == HttpStatus::forbidden);
      CHECK(wrongByPasskey() == HttpStatus::forbidden);
      CHECK(wrongByKey() == HttpStatus::forbidden);
      CHECK(wrongByPasskey() == HttpStatus::forbidden);
      CHECK(f.state().armed);
      CHECK(wrongByKey() == HttpStatus::forbidden);
      // Closed, for both, and for the right password too
      CHECK(!f.state().armed);
      CHECK(f.keyEnrollBegin().status == HttpStatus::conflict);
      CHECK(f.enrollBegin().status == HttpStatus::conflict);
      // ... and the other way round: the fifth by the passkey's route
      f.start(password);
      CHECK(f.state().armed);
      for (int i = 0; i < 2; ++i)
      {
         CHECK(wrongByPasskey() == HttpStatus::forbidden);
         CHECK(wrongByKey() == HttpStatus::forbidden);
      }
      CHECK(wrongByPasskey() == HttpStatus::forbidden);
      CHECK(!f.state().armed);
      CHECK(f.keyEnrollBegin().status == HttpStatus::conflict);
      // A start is a start
      f.start(password);
      CHECK(f.state().armed);
   }

   // A right password: a challenge, the admin host and the vault's
   // challenge, and nothing else. It spends nothing.
   {
      auto reply = f.keyEnrollBegin();
      INFO(text(reply));
      REQUIRE(reply.status == HttpStatus::ok);
      auto said = psio::from_ijson<psio::json_value>(text(reply));
      REQUIRE(said.as_object());
      CHECK(said.as_object()->size() == 3);
      auto begin = as<KeyChallenge>(reply);
      CHECK(begin.challenge.size() == 43);
      CHECK(begin.rpId == adminHost);
      REQUIRE(begin.vault.has_value());
      CHECK(rawBytes(begin.vault->publicKey).size() == 65);
      CHECK(rawBytes(begin.vault->nonce).size() == 32);
      CHECK(f.state().armed);
      CHECK(!f.state().enrolled);
   }

   // WHAT DOES NOT SET THE ADMIN UP. Each is refused, signs nobody in and
   // leaves the node without an admin.
   auto notSetUp = [&](const HttpReply& reply)
   {
      INFO(text(reply));
      CHECK(reply.status == HttpStatus::badRequest);
      CHECK(cookieOf(reply).empty());
      CHECK(!f.state().enrolled);
   };
   {
      // A proof made for a sign-in
      auto begin = as<KeyChallenge>(f.keyEnrollBegin());
      auto box   = boxBytes(*begin.vault, key.unlock);
      notSetUp(f.keyEnrollFinish(begin.challenge, key.publicKey,
                                 key.proof("sign-in", adminHost, begin.challenge, box), box));
   }
   {
      // A proof for another host
      auto begin = as<KeyChallenge>(f.keyEnrollBegin());
      auto box   = boxBytes(*begin.vault, key.unlock);
      notSetUp(f.keyEnrollFinish(begin.challenge, key.publicKey,
                                 key.proof("enroll", "x-admin.other.io", begin.challenge, box),
                                 box));
   }
   {
      // A proof by another key than the one whose public half is sent
      auto begin = as<KeyChallenge>(f.keyEnrollBegin());
      auto box   = boxBytes(*begin.vault, key.unlock);
      notSetUp(f.keyEnrollFinish(begin.challenge, key.publicKey,
                                 other.proof("enroll", adminHost, begin.challenge, box), box));
   }
   {
      // A proof for another box than the one that is sent, and for none
      auto begin = as<KeyChallenge>(f.keyEnrollBegin());
      auto box   = boxBytes(*begin.vault, key.unlock);
      auto sent  = boxBytes(*begin.vault, other.unlock);
      notSetUp(f.keyEnrollFinish(begin.challenge, key.publicKey,
                                 key.proof("enroll", adminHost, begin.challenge, box), sent));
      begin = as<KeyChallenge>(f.keyEnrollBegin());
      box   = boxBytes(*begin.vault, key.unlock);
      notSetUp(f.keyEnrollFinish(begin.challenge, key.publicKey,
                                 key.proof("enroll", adminHost, begin.challenge, ""), box));
   }
   {
      // A proof over another challenge of the node's than the one it is sent with
      auto first  = as<KeyChallenge>(f.keyEnrollBegin());
      auto second = as<KeyChallenge>(f.keyEnrollBegin());
      auto box    = boxBytes(*second.vault, key.unlock);
      notSetUp(f.keyEnrollFinish(second.challenge, key.publicKey,
                                 key.proof("enroll", adminHost, first.challenge, box), box));
   }
   {
      // A public key that is not a P-256 key; a signature that is not 64 bytes
      auto begin = as<KeyChallenge>(f.keyEnrollBegin());
      auto box   = boxBytes(*begin.vault, key.unlock);
      notSetUp(f.keyEnrollFinish(begin.challenge, std::string(91, '\x04'),
                                 key.proof("enroll", adminHost, begin.challenge, box), box));
      begin = as<KeyChallenge>(f.keyEnrollBegin());
      box   = boxBytes(*begin.vault, key.unlock);
      notSetUp(f.keyEnrollFinish(begin.challenge, key.publicKey, std::string(63, '\x01'), box));
   }
   {
      // A challenge that was given for a passkey's enrolment, and a key's
      // challenge at a passkey's: each is good for what it was given for
      auto passkeys = as<Challenge>(f.enrollBegin()).challenge;
      notSetUp(f.keyEnrollFinish(passkeys, key.publicKey,
                                 key.proof("enroll", adminHost, passkeys, ""), std::nullopt));
      auto keys = as<KeyChallenge>(f.keyEnrollBegin()).challenge;
      notSetUp(f.enrollFinish(keys, clientData("webauthn.create", keys, ownOrigin),
                              authData(adminHost, 0x45), b64(f.passkey.pub.data)));
      // A challenge the node never gave
      notSetUp(f.keyEnrollFinish(std::string(43, 'A'), key.publicKey,
                                 key.proof("enroll", adminHost, std::string(43, 'A'), ""),
                                 std::nullopt));
   }

   // THE SET-UP: the key's public half, its proof, and its unlock secret
   // in a box. The admin is the key, the visitor is signed in, the vault
   // is made for the key, and the one-time password is spent.
   f.start(password);
   auto begin = as<KeyChallenge>(f.keyEnrollBegin());
   auto box   = boxBytes(*begin.vault, key.unlock);
   auto proof = key.proof("enroll", adminHost, begin.challenge, box);
   auto reply = f.keyEnrollFinish(begin.challenge, key.publicKey, proof, box);
   INFO(text(reply));
   auto said = as<VaultSignedIn>(reply);
   CHECK(said.signedIn);
   CHECK(said.vault == "made");
   CHECK(!hasHeader(reply, "access-control-allow-origin"));
   auto session = cookieOf(reply);
   REQUIRE(session.size() == 43);
   {
      auto state = f.state({cookie(session)});
      CHECK(state.enrolled);
      CHECK(state.keyAdmin);
      CHECK(!state.armed);
      CHECK(state.signedIn);
      CHECK(f.send("GET", "/config", "", {remote, cookie(session)}).status == HttpStatus::ok);
      auto view = f.vault({remote, cookie(session)});
      CHECK(view.state() == "unlocked");
      CHECK(view.admins() == 1);
      // The vault knows the admin by the hash of the public key, under
      // the name a passkey is enrolled with
      CHECK(view.admin(key.identifier) == "sealed");
      CHECK(view.mine() == std::pair{hex(key.identifier), std::string{"sealed"}});
      CHECK(view.canUnlock());
   }
   // Once: the same request again sets nothing up
   CHECK(f.keyEnrollFinish(begin.challenge, key.publicKey, proof, box).status ==
         HttpStatus::conflict);
   // The password is spent, for both ways, also after a start
   CHECK(f.keyEnrollBegin().status == HttpStatus::conflict);
   f.start(password);
   CHECK(f.state().enrolled);
   CHECK(f.state().keyAdmin);
   CHECK(!f.state().armed);
   CHECK(f.keyEnrollBegin().status == HttpStatus::conflict);
   CHECK(f.enrollBegin().status == HttpStatus::conflict);
   CHECK(f.state({cookie(session)}).signedIn);
}

TEST_CASE("x-admin key: a sign-in is the key's signature for this node's challenge, and the vault is asked nothing before it holds")
{
   Fixture f{Fixture::production};
   f.start(password);
   const auto key   = AdminKey::of(0x31);
   const auto other = AdminKey::of(0x32);
   auto       first = f.keyEnroll(key);
   REQUIRE(as<VaultSignedIn>(first).vault == "made");
   auto session = cookieOf(first);
   REQUIRE(session.size() == 43);
   REQUIRE(f.post("/vault/lock", "", {remote, cookie(session)}).status == HttpStatus::ok);
   REQUIRE(f.vault({remote, cookie(session)}).state() == "locked");

   // EACH OF THESE COMES WITH THE BOX THAT WOULD UNLOCK THE VAULT: the
   // admin's unlock secret, sealed to the challenge it is sent with. The
   // vault stays locked and lists who it listed, so it was not asked; the
   // answer is the one sentence, and nobody is signed in. (The fault: the
   // vault asked first, or a box taken for the proof.)
   auto refused = [&](const HttpReply& reply, const std::string& why = notTheKey)
   {
      INFO(text(reply));
      CHECK(reply.status == HttpStatus::forbidden);
      CHECK(as<Refusal>(HttpReply{.status = HttpStatus::ok, .body = reply.body}).error == why);
      CHECK(cookieOf(reply).empty());
      auto view = f.vault({remote, cookie(session)});
      CHECK(view.state() == "locked");
      CHECK(view.admins() == 1);
   };
   {
      // Another key's signature
      auto begin = f.keyBegin();
      auto box   = boxBytes(*begin.vault, key.unlock);
      refused(f.keyFinish(begin.challenge, other.proof("sign-in", adminHost, begin.challenge, box),
                          box));
   }
   {
      // The admin's signature for a set-up
      auto begin = f.keyBegin();
      auto box   = boxBytes(*begin.vault, key.unlock);
      refused(f.keyFinish(begin.challenge, key.proof("enroll", adminHost, begin.challenge, box),
                          box));
   }
   {
      // ... for another host
      auto begin = f.keyBegin();
      auto box   = boxBytes(*begin.vault, key.unlock);
      refused(f.keyFinish(begin.challenge,
                          key.proof("sign-in", "x-admin.other.io", begin.challenge, box), box));
      begin = f.keyBegin();
      box   = boxBytes(*begin.vault, key.unlock);
      refused(f.keyFinish(begin.challenge,
                          key.proof("sign-in", "psibase.io", begin.challenge, box), box));
   }
   {
      // ... over another challenge of this node's
      auto one = f.keyBegin();
      auto two = f.keyBegin();
      auto box = boxBytes(*two.vault, key.unlock);
      refused(f.keyFinish(two.challenge, key.proof("sign-in", adminHost, one.challenge, box), box));
   }
   {
      // ... with another box than the one it signed, and with a box where it signed none
      auto begin = f.keyBegin();
      auto box   = boxBytes(*begin.vault, key.unlock);
      auto again = boxBytes(*begin.vault, key.unlock);
      refused(f.keyFinish(begin.challenge, key.proof("sign-in", adminHost, begin.challenge, box),
                          again));
      begin = f.keyBegin();
      box   = boxBytes(*begin.vault, key.unlock);
      refused(f.keyFinish(begin.challenge, key.proof("sign-in", adminHost, begin.challenge, ""),
                          box));
   }
   {
      // What is not a signature at all
      auto begin = f.keyBegin();
      auto box   = boxBytes(*begin.vault, key.unlock);
      refused(f.keyFinish(begin.challenge, std::string(64, '\0'), box));
      begin = f.keyBegin();
      box   = boxBytes(*begin.vault, key.unlock);
      refused(f.keyFinish(begin.challenge, std::string(63, '\x01'), box));
   }
   // A challenge the node never gave
   refused(f.keyFinish(std::string(43, 'A'), key.proof("sign-in", adminHost, std::string(43, 'A'), ""),
                       std::nullopt),
           "The challenge was not given for a sign-in with a secret key, was used, or has expired");

   // (The node's challenges are counted: a start forgets them.)
   f.start(password);

   // The admin's signature with no box: signed in, and the vault, which
   // was shown nothing, is locked still
   {
      auto begin = f.keyBegin();
      auto reply = f.keyFinish(begin.challenge,
                               key.proof("sign-in", adminHost, begin.challenge, ""), std::nullopt);
      CHECK(as<VaultSignedIn>(reply).vault == "no-prf");
      CHECK(cookieOf(reply).size() == 43);
      CHECK(f.vault({remote, cookie(session)}).state() == "locked");
   }

   // THE SIGN-IN: the admin's signature for this challenge and this box
   auto begin = f.keyBegin();
   auto box   = boxBytes(*begin.vault, key.unlock);
   auto proof = key.proof("sign-in", adminHost, begin.challenge, box);
   {
      auto reply = f.keyFinish(begin.challenge, proof, box);
      INFO(text(reply));
      auto said = as<VaultSignedIn>(reply);
      CHECK(said.signedIn);
      CHECK(said.vault == "unlocked");
      auto signedIn = cookieOf(reply);
      REQUIRE(signedIn.size() == 43);
      CHECK(f.state({cookie(signedIn)}).signedIn);
      CHECK(f.send("GET", "/config", "", {remote, cookie(signedIn)}).status == HttpStatus::ok);
      auto view = f.vault({remote, cookie(signedIn)});
      CHECK(view.state() == "unlocked");
      CHECK(view.mine() == std::pair{hex(key.identifier), std::string{"sealed"}});
   }
   // A PROOF IS GOOD ONCE: the same request again, taken from the wire,
   // signs nobody in and unlocks nothing
   REQUIRE(f.post("/vault/lock", "", {remote, cookie(session)}).status == HttpStatus::ok);
   refused(f.keyFinish(begin.challenge, proof, box),
           "The challenge was not given for a sign-in with a secret key, was used, or has expired");

   // A change to the vault by this admin is the key's unlock secret in a
   // box again, as a passkey's touch is
   CHECK(as<VaultSignedIn>(f.keySignIn(key)).vault == "unlocked");
   {
      auto set = [&](const Secret& unlock)
      {
         return f.post("/vault/set-secret",
                       std::format(R"({{"label":"x-signup.github","value":"v","touch":{}}})",
                                   f.touch(session, unlock)),
                       {remote, cookie(session)});
      };
      // (Another key's: the vault's own refusal, and nothing is set.)
      CHECK(set(other.unlock).status == HttpStatus::forbidden);
      CHECK(secretsOf(f.vault({remote, cookie(session)}).json).empty());
      auto reply = set(key.unlock);
      INFO(text(reply));
      CHECK(reply.status == HttpStatus::ok);
      CHECK(secretsOf(f.vault({remote, cookie(session)}).json) ==
            std::vector<std::string>{"x-signup.github"});
   }

   // A NODE WHOSE ADMIN IS A KEY REFUSES THE PASSKEY'S ROUTES, in words
   for (std::string path : {"/admin-login/begin", "/admin-login/finish"})
   {
      INFO(path);
      auto reply = f.post(path, "{}");
      CHECK(reply.status == HttpStatus::conflict);
      CHECK(as<Refusal>(HttpReply{.status = HttpStatus::ok, .body = reply.body}).error ==
            adminIsKey);
   }
   {
      auto reply = f.enrollBegin();
      CHECK(reply.status == HttpStatus::conflict);
      CHECK(as<Refusal>(HttpReply{.status = HttpStatus::ok, .body = reply.body}).error ==
            adminIsKey);
      auto challenge = std::string(43, 'A');
      CHECK(f.enrollFinish(challenge, clientData("webauthn.create", challenge, ownOrigin),
                           authData(adminHost, 0x45), b64(f.passkey.pub.data))
                .status == HttpStatus::badRequest);
      CHECK(f.state().keyAdmin);
   }
}

TEST_CASE("x-admin key: a node whose admin is a passkey, or that has none, refuses the key's routes")
{
   Fixture f{Fixture::production};
   f.start(password);
   const auto key = AdminKey::of(0x41);
   auto       says = [](const HttpReply& reply, const std::string& words)
   {
      INFO(text(reply));
      CHECK(reply.status == HttpStatus::conflict);
      CHECK(as<Refusal>(HttpReply{.status = HttpStatus::ok, .body = reply.body}).error == words);
      CHECK(cookieOf(reply).empty());
   };
   // No admin yet: there is nobody to sign in as
   says(f.post("/admin-login/key/begin", "{}"), "This node has no admin yet");
   says(f.keyFinish(std::string(43, 'A'), key.proof("sign-in", adminHost, std::string(43, 'A'), ""),
                    std::nullopt),
        "This node has no admin yet");

   // A passkey is enrolled: the key's four routes refuse, the right
   // one-time password and a well-made proof included
   auto unused = as<KeyChallenge>(f.keyEnrollBegin());
   REQUIRE(f.enroll().status == HttpStatus::ok);
   CHECK(f.state().enrolled);
   CHECK(!f.state().keyAdmin);
   says(f.post("/admin-login/key/begin", "{}"), adminIsPasskey);
   says(f.keyFinish(std::string(43, 'A'), key.proof("sign-in", adminHost, std::string(43, 'A'), ""),
                    std::nullopt),
        adminIsPasskey);
   says(f.keyEnrollBegin(), adminIsPasskey);
   {
      // (A challenge that was given for a key's set-up before the passkey was enrolled)
      auto box = boxBytes(*unused.vault, key.unlock);
      says(f.keyEnrollFinish(unused.challenge, key.publicKey,
                             key.proof("enroll", adminHost, unused.challenge, box), box),
           adminIsPasskey);
   }
   // The admin is the passkey still, and it signs in as before
   CHECK(!f.state().keyAdmin);
   CHECK(f.signIn().status == HttpStatus::ok);
}

TEST_CASE("x-admin key: the same 32 bytes unlock the same vault as a passkey's answer and as a secret key")
{
   // The key's 32 bytes stand where a passkey's PRF answer stands: the
   // vault is shown the same unlock secret in the same box, under the
   // admin's id, and cannot tell which it was.
   //
   // x-admin makes no unlock secret (the page does), so the two sides are
   // taken from where each page is held to a number, and not from one
   // function of this test called twice. BY A PASSKEY: what the passkey
   // page's own vector gives for an answer of 0x66 thirty-two times
   // (packages/local/XAdmin/ui/test/vault-box.test.mjs). BY THE KEY'S
   // ROUTE: the `unlockSecret` that the definition holds for the key of
   // the same 32 bytes (rust/node/psinode-vault, admin-key-vectors.json),
   // to which the page's code for a key is held. A key's route that made
   // its unlock secret in any other way would have another number there,
   // and the passkey below would not open the vault the key made.
   Fixture f{Fixture::production};
   f.start(password);
   std::array<unsigned char, 32> bytes;
   bytes.fill(0x66);
   auto secretFrom = [](std::string_view text)
   {
      auto raw = unhex(text);
      REQUIRE(raw.size() == 32);
      Secret secret;
      std::copy(raw.begin(), raw.end(), secret.begin());
      return secret;
   };
   const Secret byAPasskey =
       secretFrom("32f8c80765f8ad5cf66a3324b1f95747ec963a95e85f4e0367e1433a0c0cb97e");
   auto        vectors = adminKeyVectors();
   const auto* keys    = vectors.find("keys");
   REQUIRE(keys);
   REQUIRE(keys->as_array());
   REQUIRE(keys->as_array()->size() >= 2);
   const auto& same    = (*keys->as_array())[0];
   const auto& another = (*keys->as_array())[1];
   REQUIRE(vectorText(same, "key") == hex(bytes));
   REQUIRE(vectorText(another, "key") != hex(bytes));
   AdminKey key{bytes};
   key.unlock                = secretFrom(vectorText(same, "unlockSecret"));
   const Secret ofAnotherKey = secretFrom(vectorText(another, "unlockSecret"));

   // The vault is made by the key's set-up, with the number of the key's route
   auto made = f.keyEnroll(key);
   REQUIRE(as<VaultSignedIn>(made).vault == "made");
   auto session = cookieOf(made);
   REQUIRE(session.size() == 43);
   REQUIRE(f.post("/vault/lock", "", {remote, cookie(session)}).status == HttpStatus::ok);

   // ... and unlocked by a PASSKEY of the same id whose answer is the
   // same 32 bytes, with the number of the passkey's page. (What the
   // key's route makes of another key is not this admin's.)
   Passkey passkey;
   passkey.id = key.identifier;
   f.enrolled(passkey);
   CHECK(!f.state().keyAdmin);
   CHECK(f.vaultSignIn(ofAnotherKey).first == theOneSentence);
   CHECK(f.vault({remote, cookie(session)}).state() == "locked");
   CHECK(f.vaultSignIn(byAPasskey).first == "unlocked");
   CHECK(f.vault({remote, cookie(session)}).state() == "unlocked");

   // ... and by the KEY again, with the admin a secret key once more
   REQUIRE(f.post("/vault/lock", "", {remote, cookie(session)}).status == HttpStatus::ok);
   f.enrolledKey(key);
   CHECK(f.state().keyAdmin);
   CHECK(as<VaultSignedIn>(f.keySignIn(key)).vault == "unlocked");
   CHECK(f.vault({remote, cookie(session)}).state() == "unlocked");
   CHECK(f.vault({remote, cookie(session)}).admins() == 1);
}

TEST_CASE("x-admin key: nothing that is made from the key is told to a caller who is not signed in with it")
{
   // A person may set up a key of their own, which can be well formed and
   // still be guessed. The public key, and the identifier that is its
   // hash, would let a guess be tested without the node: so neither is
   // said to anybody but the session the key itself made.
   SECTION("a node nobody else is an admin of")
   {
      Fixture f{Fixture::production};
      f.start(password);
      const auto key   = AdminKey::of(0x51);
      const auto other = AdminKey::of(0x52);
      auto       made  = f.keyEnroll(key);
      REQUIRE(as<VaultSignedIn>(made).vault == "made");
      auto session = cookieOf(made);
      REQUIRE(session.size() == 43);

      // EVERY ROUTE A CALLER WITHOUT A SESSION REACHES, as a stranger far
      // away and as the node's own socket (which is nobody here)
      for (const std::vector<HttpHeader>& from :
           {std::vector<HttpHeader>{remote}, std::vector<HttpHeader>{}})
      {
         auto told = [&](const HttpReply& reply)
         {
            INFO(text(reply));
            CHECK(!tellsOf(reply, key));
         };
         // The state: that the admin is a key, and no more
         {
            auto reply = f.send("GET", "/admin-login/state", "", from);
            told(reply);
            CHECK(as<State>(reply).keyAdmin);
            CHECK(as<State>(reply).enrolled);
         }
         // The passkey's routes, which on a passkey node name its credential
         told(f.post("/admin-login/begin", "{}", from));
         told(f.post("/admin-login/finish", "{}", from));
         told(f.post("/admin-login/enroll/begin", std::format(R"({{"password":"{}"}})", password),
                     from));
         told(f.post("/admin-login/enroll/finish", "{}", from));
         // The key's own: a begin gives a challenge and the vault's, and
         // NOT the public key and NOT the identifier
         {
            auto reply = f.post("/admin-login/key/begin", "{}", from);
            REQUIRE(reply.status == HttpStatus::ok);
            told(reply);
            auto said = psio::from_ijson<psio::json_value>(text(reply));
            REQUIRE(said.as_object());
            CHECK(said.as_object()->size() == 3);
            CHECK(said.find("challenge"));
            CHECK(said.find("rpId"));
            CHECK(said.find("vault"));
            // A finish by somebody who does not hold the key
            auto begin = as<KeyChallenge>(reply);
            auto box   = boxBytes(*begin.vault, other.unlock);
            auto wrong = f.post("/admin-login/key/finish",
                                std::format(R"({{"challenge":"{}","signature":"{}","box":"{}"}})",
                                            begin.challenge,
                                            b64(other.proof("sign-in", adminHost, begin.challenge,
                                                            box)),
                                            b64(box)),
                                from);
            CHECK(wrong.status == HttpStatus::forbidden);
            told(wrong);
         }
         told(f.post("/admin-login/key/finish", "{}", from));
         told(f.post("/admin-login/key/enroll/begin",
                     std::format(R"({{"password":"{}"}})", password), from));
         told(f.post("/admin-login/key/enroll/finish", "{}", from));
         told(f.post("/admin-login/token", "", from));
         told(f.post("/admin-login/out", "", from));
         // The vault's routes and the admin's own: not theirs to read
         for (std::string path : {"/vault", "/config", "/admin_accounts", "/handover/pending"})
         {
            auto reply = f.send("GET", path, "", from);
            told(reply);
         }
         {
            auto reply = f.send("GET", "/vault", "", from);
            CHECK(reply.status == HttpStatus::unauthorized);
         }
         for (std::string path : {"/vault/challenge", "/vault/lock", "/vault/approve"})
            told(f.post(path, "{}", from));
      }

      // WHAT THE KEY'S OWN SESSION IS TOLD: the identifier, as the id of
      // its session's admin (the vault's list, and the touch's challenge).
      // The public key is in no answer to anybody.
      {
         auto view = f.send("GET", "/vault", "", {remote, cookie(session)});
         REQUIRE(view.status == HttpStatus::ok);
         CHECK(text(view).find(hex(key.identifier)) != std::string::npos);
         CHECK(!tells(view, key.publicKey));
         CHECK(f.vault({remote, cookie(session)}).mine() ==
               std::pair{hex(key.identifier), std::string{"sealed"}});
         auto touch = f.post("/vault/challenge", "", {remote, cookie(session)});
         REQUIRE(touch.status == HttpStatus::ok);
         CHECK(as<TouchChallenge>(touch).credentialId == b64(key.identifier));
         CHECK(!tells(touch, key.publicKey));
         auto state = f.send("GET", "/admin-login/state", "", {cookie(session)});
         CHECK(!tellsOf(state, key));
      }
   }

   SECTION("a test node, whose socket reads the vault's state without a session")
   {
      // (The node's socket is an admin's on a test node, and the vault
      // lists its admins by their ids: the key admin's is left out for it.)
      Fixture f;
      f.start(password);
      const auto key  = AdminKey::of(0x53);
      auto       made = f.keyEnroll(key);
      INFO(text(made));
      // A test node's vault was made by its test option: the key is
      // recorded and waits, as a passkey would
      CHECK(as<VaultSignedIn>(made).vault == "waiting");
      auto session = cookieOf(made);
      REQUIRE(session.size() == 43);

      auto mine = f.vault({cookie(session)});
      CHECK(mine.mine().first == hex(key.identifier));
      CHECK(mine.admin(key.identifier) == "waiting");

      auto bySocket = f.send("GET", "/vault");
      INFO(text(bySocket));
      REQUIRE(bySocket.status == HttpStatus::ok);
      CHECK(!tellsOf(bySocket, key));
      VaultView theirs{psio::from_ijson<psio::json_value>(text(bySocket))};
      // The same admins, the key's without its id
      CHECK(theirs.admins() == mine.admins());
      CHECK(theirs.admin(key.identifier).empty());
      CHECK(theirs.mine().first.empty());
      CHECK(theirs.why().starts_with("This session is not the admin's secret key's"));
      CHECK(!tellsOf(f.send("GET", "/admin-login/state"), key));
      CHECK(!tellsOf(f.post("/admin-login/key/begin", "{}"), key));
   }
}

TEST_CASE("x-admin key: a chain account appointed as admin is not told the key admin's identifier")
{
   // (A chain of a node nobody signed in to: the vault is the key's to make.)
   DefaultTestChain chain{DefaultTestChain::defaultPackages(), false, {}, true, false};
   Fixture          f(chain);
   f.setPassword(password);
   const auto key  = AdminKey::of(0x61);
   auto       made = f.keyEnroll(key);
   REQUIRE(as<VaultSignedIn>(made).vault == "made");
   auto session = cookieOf(made);
   REQUIRE(session.size() == 43);

   auto alice = chain.addAccount("alice");
   REQUIRE(f.send("POST", "/admin_accounts", R"({"account":"alice","admin":true})",
                  {remote, cookie(session), {"Origin", ownOrigin}})
               .status == HttpStatus::ok);
   auto             aliceToken = chain.login(alice, SystemService::Accounts::service);
   const HttpHeader byBearer{"Authorization", "Bearer " + aliceToken};

   // The account reads the vault's state, as any admin does: who the
   // vault's admin is, by its id, is not in it
   auto reply = f.send("GET", "/vault", "", {remote, byBearer, {"Origin", ownOrigin}});
   INFO(text(reply));
   REQUIRE(reply.status == HttpStatus::ok);
   CHECK(!tellsOf(reply, key));
   VaultView view{psio::from_ijson<psio::json_value>(text(reply))};
   CHECK(view.state() == "unlocked");
   CHECK(view.admins() == 1);
   CHECK(view.admin(key.identifier).empty());
   CHECK(view.mine().first.empty());
   CHECK(!view.canUnlock());
   CHECK(view.why().starts_with("This session is not the admin's secret key's"));
   // ... and it administers nothing of the vault, in words that name what this node's admin is
   for (std::string path : {"/vault/lock", "/vault/challenge"})
   {
      INFO(path);
      auto refused = f.send("POST", path, "", {remote, byBearer, {"Origin", ownOrigin}});
      CHECK(refused.status == HttpStatus::forbidden);
      CHECK(!tellsOf(refused, key));
      CHECK(as<Refusal>(HttpReply{.status = HttpStatus::ok, .body = refused.body})
                .error.starts_with("Only a session of the admin's secret key"));
   }
   // The key's own session is told it
   CHECK(f.vault({remote, cookie(session)}).admin(key.identifier) == "sealed");
}

// ---------------------------------------------------------------------------
// A TEST NODE'S VAULT AND AN ADMIN WHO SIGNED IN FROM A BROWSER
// (gofractally/psibase#3019).
//
// A test node's vault is opened by the node's test option, says
// `development`, and asks for no touch (VAULT.md, section 9). A secret key
// or a passkey that is set up there is recorded by that vault and waits:
// it unlocks nothing, so no touch of it is one the vault would take. An
// admin who signed in there changes the test vault as the node's socket
// does, with no touch. It is the vault's word `development` that waives
// the touch and nothing about the session: on any other node nothing is
// changed without one.

namespace
{
   // What an admin does to the vault from the admin page with no touch, on a
   // node whose vault asks for none: each a path and its body. In this order
   // each can be done after the ones before it, by anybody, any number of
   // times.
   std::vector<std::pair<std::string, std::string>> changesWithNoTouch()
   {
      return {{"/vault/set-secret", R"({"label":"x-signup.github","value":"typed-by-the-admin"})"},
              {"/vault/remove-secret", R"({"label":"x-signup.github"})"},
              {"/vault/account-key", R"({"label":"node.account.producer"})"},
              {"/vault/sign-as-accounts",
               std::format(R"({{"label":"node.account.producer","value":"{}"}})",
                           b64(std::string(32, '\x5a')))},
              {"/vault/prepare", R"({"label":"node.account.producer"})"},
              {"/vault/activate", R"({"label":"node.account.producer"})"}};
   }

   bool saysDevelopment(const VaultView& view)
   {
      const auto* said = view.json.find("development");
      REQUIRE(said);
      REQUIRE(said->as_bool());
      return *said->as_bool();
   }
}  // namespace

TEST_CASE("x-admin vault: on a test node an admin who signed in changes the vault with no touch, as its socket does")
{
   Fixture f;
   f.start(password);
   f.setProducer("prod");
   std::string session;
   SECTION("signed in with a secret key")
   {
      auto made = f.keyEnroll(AdminKey::of(0x71));
      INFO(text(made));
      REQUIRE(made.status == HttpStatus::ok);
      session = cookieOf(made);
   }
   SECTION("signed in with a passkey")
   {
      auto made = f.enroll();
      INFO(text(made));
      REQUIRE(made.status == HttpStatus::ok);
      session = cookieOf(made);
   }
   REQUIRE(session.size() == 43);
   // From a browser: not the node's socket, and the admin page's own request
   const std::vector<HttpHeader> mine{remote, cookie(session)};
   {
      // The vault says it is a test node's, and the session is one that an
      // admin's key or passkey made. (What this is not: a session with no
      // credential, which was never asked for a touch.)
      auto view = f.vault(mine);
      CHECK(view.state() == "unlocked");
      CHECK(saysDevelopment(view));
      CHECK(!view.mine().first.empty());
   }
   auto names = [&] { return secretsOf(f.vault(mine).json); };

   // EVERY CHANGE, BY THE SESSION. (The fault: a touch asked of a session on
   // a node whose vault takes none. The page, which sends none there, could
   // change nothing: 400.)
   const auto       changes = changesWithNoTouch();
   std::vector<int> bySession;
   for (const auto& [path, body] : changes)
   {
      INFO(path);
      auto reply = f.post(path, body, mine);
      INFO(text(reply));
      CHECK(reply.status != HttpStatus::badRequest);
      CHECK(text(reply).find("typed-by-the-admin") == std::string::npos);
      if (path == "/vault/set-secret")
      {
         REQUIRE(reply.status == HttpStatus::ok);
         CHECK(names() == std::vector<std::string>{"x-signup.github"});
         // (The node's one vault: its socket reads the same.)
         CHECK(secretsOf(f.vault({}).json) == std::vector<std::string>{"x-signup.github"});
      }
      if (path == "/vault/remove-secret")
      {
         REQUIRE(reply.status == HttpStatus::ok);
         CHECK(names().empty());
      }
      if (path == "/vault/account-key")
      {
         REQUIRE(reply.status == HttpStatus::ok);
      }
      bySession.push_back(static_cast<int>(reply.status));
   }
   // THE MEASURE: the node's socket, which is a test node's admin by
   // itself, asks the same after it and is answered the same.
   std::vector<int> bySocket;
   for (const auto& [path, body] : changes)
      bySocket.push_back(static_cast<int>(f.post(path, body).status));
   CHECK(bySession == bySocket);
   CHECK(names().empty());

   // THE HAND-OVER OF THE PRODUCER'S ACCOUNT is begun with no touch, and is
   // the session's own: the node's socket does not end it. (The faults: the
   // touch asked for; the request kept as nobody's, so that any admin of
   // the node ends it.)
   {
      auto begun = f.post("/handover/begin", beginBody("prod", handoverState), mine);
      INFO(text(begun));
      REQUIRE(begun.status == HttpStatus::noContent);
      CHECK(pendingStatus(f, "prod", handoverState) == HttpStatus::noContent);
      auto row = XAdmin{}.open<HandoverRequestTable>().get({});
      REQUIRE(row.has_value());
      CHECK(row->session.size() == 64);
      CHECK(f.post("/handover/finish", finishBody(handoverState)).status == HttpStatus::noContent);
      CHECK(pendingStatus(f, "prod", handoverState) == HttpStatus::noContent);
      CHECK(f.post("/handover/finish", finishBody(handoverState), mine).status ==
            HttpStatus::noContent);
      CHECK(pendingStatus(f, "prod", handoverState) == HttpStatus::notFound);
   }

   // A touch, on a node that asks for none, is no request of the page's
   CHECK(f.post("/vault/set-secret",
                R"({"label":"x-signup.github","value":"v","touch":{"nonce":"AA","box":"AA"}})", mine)
             .status == HttpStatus::badRequest);
   CHECK(names().empty());

   // ONLY AN ADMIN. The same requests from a browser with no session, with
   // the session's cookie from a page of another site, and with a cookie
   // that is no session's change nothing. (The fault: the test node's rule
   // taken for "anybody": the vault's word waives the touch, and not the
   // admin check before it.)
   for (const std::vector<HttpHeader>& nobody :
        {std::vector<HttpHeader>{remote, {"Origin", ownOrigin}},
         std::vector<HttpHeader>{remote, cookie(session),
                                 {"Origin", "https://x-admin.psibase.io.evil.example"}},
         std::vector<HttpHeader>{remote, cookie(std::string(43, 'A')), {"Origin", ownOrigin}}})
   {
      for (const auto& [path, body] : changes)
      {
         INFO(path);
         auto status = f.send("POST", path, body, nobody).status;
         CHECK((status == HttpStatus::unauthorized || status == HttpStatus::forbidden));
      }
      auto status =
          f.send("POST", "/handover/begin", beginBody("prod", otherState), nobody).status;
      CHECK((status == HttpStatus::unauthorized || status == HttpStatus::forbidden));
      CHECK(pendingStatus(f, "prod", otherState) == HttpStatus::notFound);
      CHECK(names().empty());
   }
}

TEST_CASE("x-admin vault: on a node that is not a test node a secret key's session changes nothing without the key")
{
   // The other half of the test node's rule, so that it cannot reach a
   // node a key unlocks: there the session alone is not the admin's
   // presence, as it is not for a passkey's.
   Fixture f{Fixture::production};
   f.start(password);
   f.setProducer("prod");
   const auto key  = AdminKey::of(0x73);
   auto       made = f.keyEnroll(key);
   INFO(text(made));
   REQUIRE(as<VaultSignedIn>(made).vault == "made");
   auto session = cookieOf(made);
   REQUIRE(session.size() == 43);
   const std::vector<HttpHeader> mine{remote, cookie(session)};
   {
      auto view = f.vault(mine);
      CHECK(view.state() == "unlocked");
      CHECK(!saysDevelopment(view));
      CHECK(view.mine() == std::pair{hex(key.identifier), std::string{"sealed"}});
   }
   auto names = [&] { return secretsOf(f.vault(mine).json); };
   REQUIRE(f.post("/vault/account-key", R"({"label":"node.account.producer"})", mine).status ==
           HttpStatus::ok);

   // WITHOUT A TOUCH NOTHING IS CHANGED AND NOTHING IS SIGNED
   for (const auto& [path, body] : changesWithNoTouch())
   {
      if (path == "/vault/account-key")
         continue;
      INFO(path);
      auto reply = f.post(path, body, mine);
      INFO(text(reply));
      CHECK(reply.status == HttpStatus::badRequest);
      CHECK(names().empty());
   }
   // ... and no hand-over is begun: said of a key
   {
      auto reply = f.post("/handover/begin", beginBody("prod", handoverState), mine);
      INFO(text(reply));
      CHECK(reply.status == HttpStatus::badRequest);
      CHECK(said(reply) == "The secret key's touch is missing");
      CHECK(pendingStatus(f, "prod", handoverState) == HttpStatus::notFound);
   }
   // With the key's touch the same change is made: the touch was what was missing
   {
      auto reply = f.post("/vault/set-secret",
                          std::format(R"({{"label":"x-signup.github","value":"v","touch":{}}})",
                                      f.touch(session, key.unlock)),
                          mine);
      INFO(text(reply));
      CHECK(reply.status == HttpStatus::ok);
      CHECK(names() == std::vector<std::string>{"x-signup.github"});
   }
}

// ---------------------------------------------------------------------------
// A SECRET KEY'S CHALLENGES ARE GOOD FOR WHAT THEY WERE GIVEN FOR, ONCE, AND
// FOR THEIR LIFETIME; and the route of the test node's password is gone.

TEST_CASE("x-admin key: a challenge of a set-up is not one of a sign-in, nor the other way round")
{
   // With the key itself, and its true proof for the route it is sent to:
   // what is refused is the challenge, for what it was given for. (The
   // fault: one kind of challenge taken for the other, so that a proof
   // made for a set-up signs somebody in, or a sign-in's sets an admin up.)
   Fixture f{Fixture::production};
   f.start(password);
   const auto key = AdminKey::of(0x75);

   // A SET-UP'S CHALLENGE, AT THE SIGN-IN'S FINISH. It is given while the
   // node has no admin; the node's admin then becomes this key (the row is
   // put here, so that the one-time password stays unspent for below).
   {
      auto setUp = as<KeyChallenge>(f.keyEnrollBegin());
      REQUIRE(setUp.vault.has_value());
      {
         auto row = XAdmin{}.open<AdminChallengeTable>().get(setUp.challenge);
         REQUIRE(row.has_value());
         CHECK(row->purpose == AdminChallengeRow::keyEnroll);
      }
      f.enrolledKey(key);
      REQUIRE(f.state().keyAdmin);
      auto box = boxBytes(*setUp.vault, key.unlock);
      for (std::string purpose : {"sign-in", "enroll"})
      {
         INFO(purpose);
         auto reply = f.keyFinish(setUp.challenge,
                                  key.proof(purpose, adminHost, setUp.challenge, box), box);
         INFO(text(reply));
         CHECK(reply.status == HttpStatus::forbidden);
         CHECK(said(reply) == "The challenge was not given for a sign-in with a secret key, was "
                              "used, or has expired");
         CHECK(cookieOf(reply).empty());
      }
   }

   // A SIGN-IN'S CHALLENGE, AT THE SET-UP'S FINISH. It is given while the
   // admin is a key; the node then has no admin again (which no route
   // does: the row is taken out here) and is armed as before.
   {
      auto signIn = f.keyBegin();
      REQUIRE(signIn.vault.has_value());
      {
         auto row = XAdmin{}.open<AdminChallengeTable>().get(signIn.challenge);
         REQUIRE(row.has_value());
         CHECK(row->purpose == AdminChallengeRow::keySignIn);
      }
      {
         auto table = XAdmin{}.open<AdminPasskeyTable>();
         auto row   = table.get({});
         REQUIRE(row.has_value());
         table.remove(*row);
      }
      REQUIRE(!f.state().enrolled);
      REQUIRE(f.state().armed);
      auto box = boxBytes(*signIn.vault, key.unlock);
      for (std::string purpose : {"enroll", "sign-in"})
      {
         INFO(purpose);
         auto reply = f.keyEnrollFinish(signIn.challenge, key.publicKey,
                                        key.proof(purpose, adminHost, signIn.challenge, box), box);
         INFO(text(reply));
         CHECK(reply.status == HttpStatus::badRequest);
         CHECK(said(reply) == "The challenge was not given for setting up a secret key, was used, "
                              "or has expired");
         CHECK(cookieOf(reply).empty());
         CHECK(!f.state().enrolled);
      }
   }

   // (Each with a challenge of its own kind is taken: what was refused
   // above was the challenge, and nothing about the key or its proofs.)
   REQUIRE(as<VaultSignedIn>(f.keyEnroll(key)).vault == "made");
   CHECK(f.keySignIn(key).status == HttpStatus::ok);
}

TEST_CASE("x-admin key: a challenge past its lifetime is refused, at a set-up and at a sign-in")
{
   Fixture f{Fixture::production};
   f.start(password);
   const auto key = AdminKey::of(0x76);
   auto now = []
   {
      return std::chrono::duration_cast<std::chrono::microseconds>(
                 std::chrono::system_clock::now().time_since_epoch())
          .count();
   };
   // The challenge's record: of this kind, good for this long from now (give
   // or take the test's own time), and then as it is one microsecond after
   auto runOut = [&](const std::string& challenge, std::uint8_t purpose, std::int64_t seconds)
   {
      auto table = XAdmin{}.open<AdminChallengeTable>();
      auto row   = table.get(challenge);
      REQUIRE(row.has_value());
      CHECK(row->purpose == purpose);
      CHECK(row->expires > now() + (seconds - 60) * 1'000'000);
      CHECK(row->expires <= now() + seconds * 1'000'000);
      row->expires = now() - 1;
      table.put(*row);
   };

   // A SET-UP: the key, its true proof and its box, and a challenge that
   // has run out (five minutes)
   {
      auto begun = as<KeyChallenge>(f.keyEnrollBegin());
      REQUIRE(begun.vault.has_value());
      runOut(begun.challenge, AdminChallengeRow::keyEnroll, 300);
      auto box   = boxBytes(*begun.vault, key.unlock);
      auto reply = f.keyEnrollFinish(begun.challenge, key.publicKey,
                                     key.proof("enroll", adminHost, begun.challenge, box), box);
      INFO(text(reply));
      CHECK(reply.status == HttpStatus::badRequest);
      CHECK(said(reply) == "The challenge was not given for setting up a secret key, was used, or "
                           "has expired");
      CHECK(cookieOf(reply).empty());
      CHECK(!f.state().enrolled);
      CHECK(f.state().armed);
   }
   // (The same with a challenge that has not: the admin is set up.)
   REQUIRE(as<VaultSignedIn>(f.keyEnroll(key)).vault == "made");

   // A SIGN-IN (two minutes)
   {
      auto begun = f.keyBegin();
      REQUIRE(begun.vault.has_value());
      runOut(begun.challenge, AdminChallengeRow::keySignIn, 120);
      auto box   = boxBytes(*begun.vault, key.unlock);
      auto reply = f.keyFinish(begun.challenge,
                               key.proof("sign-in", adminHost, begun.challenge, box), box);
      INFO(text(reply));
      CHECK(reply.status == HttpStatus::forbidden);
      CHECK(said(reply) == "The challenge was not given for a sign-in with a secret key, was used, "
                           "or has expired");
      CHECK(cookieOf(reply).empty());
   }
   CHECK(f.keySignIn(key).status == HttpStatus::ok);
}

TEST_CASE("x-admin login: the test node's development password has no route")
{
   // (gofractally/psibase#3019: a test node is signed in to as any other
   // node is. The fault: the route answering again, on a test node or on
   // any other.)
   for (auto kind : {Fixture::testNode, Fixture::production})
   {
      Fixture f{kind};
      f.start(password);
      for (const std::string body :
           {std::format(R"({{"password":"{}"}})", password), std::string{"{}"}})
      {
         auto reply = f.post("/admin-login/dev-password", body, {remote});
         INFO(text(reply));
         CHECK(reply.status == HttpStatus::notFound);
         CHECK(said(reply) == "No such route");
         CHECK(cookieOf(reply).empty());
      }
      CHECK(f.send("GET", "/admin-login/dev-password", "", {remote}).status ==
            HttpStatus::notFound);
      // Nobody was signed in and nothing was armed or spent by asking
      auto state = f.state({remote});
      CHECK(!state.signedIn);
      CHECK(!state.authorized);
      CHECK(!state.enrolled);
      CHECK(state.armed);
   }
}
