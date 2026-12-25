#include "AdminLogin.hpp"

// Botan's internal headers include public ones that announce, with a
// #pragma message, that they will be internal one day. Nothing to act on
// here: these two headers are the internal interface this file is written on.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-W#pragma-messages"
#include <botan/internal/pcurves.h>
#include <botan/internal/pcurves_instance.h>
#pragma clang diagnostic pop
#include <psibase/HttpHeaders.hpp>
#include <psibase/api.hpp>
#include <psibase/base64.hpp>
#include <psibase/crypto.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/verifier.hpp>
#include <psio/json.hpp>
#include <psio/json_value.hpp>
#include <services/local/NodeVault.hpp>
#include <services/local/XAdmin.hpp>
#include <services/local/XDb.hpp>
#include <services/system/RTransact.hpp>

#include <algorithm>
#include <array>
#include <chrono>
#include <cstdint>
#include <memory>
#include <span>
#include <vector>

// The direct admin of a node (gofractally/psibase#2395).
//
// Enrolment is armed by a one-time password in the environment variable
// PSIBASE_ADMIN_ENROLL_PASSWORD. The first visitor who gives it enrols a
// passkey for the admin host; the password is then spent. After that a
// sign-in with the passkey gives a cookie session, `__Host-ADMIN`, for the
// admin host only. A saved passkey is displaced only by starting the node
// with --admin-reset-passkey.
//
// Nothing in enrolment or sign-in calls another service: the admin page is
// what boots a chain, so this has to work when there is none. The P-256
// check is the code of verify-r1 (packages/system/VerifyR1/src/VerifyR1.cpp),
// linked in. The one call out is to r-transact, to retire the chain tokens
// a session was given, and it is made only when there are such tokens.
//
// The admin page also uses the node's other local services, on their own
// hosts, where the cookie does not go. For them it asks for a short-lived
// token (POST /admin-login/token) and presents it as
// `Authorization: Bearer padm.<token>`; see tokenAuthorizes.
//
// What is kept: the passkey's id and public key, the SHA-256 of each
// session cookie, the SHA-256 of the spent password. Neither the password
// nor a cookie's value is stored or written to the log.
//
// THE NODE'S VAULT (rust/node/psinode/VAULT.md). A sign-in with the passkey
// is also what unlocks the node's vault: the challenge of a sign-in carries
// a challenge of the vault's (a key of the node's and a nonce), the page
// sends the passkey's unlock secret in a box to that key, and the request
// that verifies the assertion hands the box to the vault. The secret is
// never seen here: the box is opened by the node. What the vault answers is
// told to the page with the session; a vault that refuses does not undo the
// sign-in. An enrolment does the same where the new passkey gave the page
// its secret when it was made (one touch instead of two); a chain account's
// session cannot. The routes under /vault are at the end.
//
// AN ADMIN WITHOUT A PASSKEY (gofractally/psibase#3019). The node's admin may
// be a secret key in a passkey's place: 32 bytes that never leave the admin's
// page. They stand exactly where a passkey's PRF answer stands (the vault is
// shown the same unlock secret in the same box and cannot tell the two
// apart), and the admin signs in with a signature by a P-256 key the page
// makes from the same 32 bytes under another label, whose public half is
// kept here as a passkey's public key is. The routes are under
// /admin-login/key/; the one check of the signature is keyProofHolds, and
// it is made before the vault is asked anything. The one-time password
// arms both ways of setting the admin up, and its wrong tries are counted
// once for both. A node has one admin, of one kind: the routes of the other
// kind refuse, in words. NOTHING THAT IS MADE FROM THE KEY (the public key,
// the identifier that is its hash) IS TOLD TO A CALLER WHO IS NOT SIGNED IN
// WITH IT: a person may set up a key of their own that can be guessed, and
// either value would let a guess be tested without the node.

using namespace psibase;

namespace LocalService::AdminLogin
{
   namespace
   {
      constexpr std::string_view passwordVariable = "PSIBASE_ADMIN_ENROLL_PASSWORD";
      constexpr std::string_view devPasswordVariable = "PSIBASE_DEV_ADMIN_PASSWORD";
      constexpr std::string_view cookieName       = "__Host-ADMIN";

      constexpr std::size_t   minPassword       = 16;
      constexpr std::size_t   maxPassword       = 256;
      constexpr std::uint32_t maxWrongTries     = 5;
      constexpr std::size_t   maxChallenges     = 16;
      constexpr std::size_t   maxSessions       = 16;
      constexpr std::size_t   maxCredentialId   = 1023;
      constexpr std::size_t   maxClientData     = 4096;
      constexpr std::size_t   maxAuthData       = 1024;
      constexpr std::size_t   maxSignature      = 80;
      // A box of the unlock secret is 125 bytes
      constexpr std::size_t   maxBox            = 256;
      constexpr std::size_t   vaultPoint        = 65;
      constexpr std::size_t   vaultNonce        = 32;
      constexpr std::size_t   maxVaultBody      = 2048;
      constexpr std::size_t   maxVaultLabel     = 64;
      constexpr std::size_t   maxVaultSecret    = 1024;
      // A secret key's proof: r || s
      constexpr std::size_t   keySignature      = 64;
      // What a secret key's proof signs begins with (keyProofHolds)
      constexpr std::string_view keyProofLabel  = "psibase node admin key proof v1";
      // What a route of the one kind of admin answers on a node that has
      // the other, or none
      constexpr std::string_view adminIsKey     = "This node's admin signs in with a secret key";
      constexpr std::string_view adminIsPasskey = "This node's admin signs in with a passkey";
      constexpr std::string_view adminIsSetUp   = "This node's admin is already set up";
      constexpr std::string_view noAdminYet     = "This node has no admin yet";
      constexpr std::string_view notTheKey      = "This is not the secret key of this node's admin";
      // The name the one admin is enrolled under (enrollBegin)
      constexpr std::string_view adminName      = "admin";
      constexpr std::size_t   maxPasswordBody   = 1024;
      // The limits above in base64url, and the JSON around them
      constexpr std::size_t   maxFinishBody     = 10240;
      constexpr std::int64_t  second            = 1'000'000;
      constexpr std::int64_t  enrollChallengeUs = 300 * second;
      constexpr std::int64_t  signInChallengeUs = 120 * second;
      constexpr std::uint32_t sessionSeconds    = 43200;
      constexpr std::string_view tokenPrefix    = "padm.";
      constexpr std::uint32_t tokenSeconds      = 600;
      // For each session, and for the callers without one as one group
      constexpr std::size_t   maxTokens         = 8;
      // Authenticator data flags
      constexpr std::uint8_t userPresent  = 0x01;
      constexpr std::uint8_t userVerified = 0x04;
      // COSE ES256: ECDSA on P-256 with SHA-256
      constexpr std::int32_t es256 = -7;

      using Bytes = std::span<const std::uint8_t>;

      Bytes bytesOf(std::string_view s)
      {
         return {reinterpret_cast<const std::uint8_t*>(s.data()), s.size()};
      }
      Bytes bytesOf(const std::vector<char>& s)
      {
         return {reinterpret_cast<const std::uint8_t*>(s.data()), s.size()};
      }

      std::int64_t nowUs()
      {
         return std::chrono::duration_cast<std::chrono::microseconds>(
                    std::chrono::system_clock::now().time_since_epoch())
             .count();
      }

      std::string hexOf(const Checksum256& hash)
      {
         static const char digits[] = "0123456789abcdef";
         std::string       result;
         result.reserve(hash.size() * 2);
         for (unsigned char b : hash)
         {
            result += digits[b >> 4];
            result += digits[b & 15];
         }
         return result;
      }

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

      Checksum256 hashOf(std::string_view s)
      {
         return sha256(s.data(), s.size());
      }

      // Takes the same time whatever the two values are
      bool sameHash(const Checksum256& a, const Checksum256& b)
      {
         unsigned char diff = 0;
         for (std::size_t i = 0; i < a.size(); ++i)
            diff |= static_cast<unsigned char>(a[i] ^ b[i]);
         return diff == 0;
      }

      std::string randomBase64Url()
      {
         char bytes[32];
         raw::getRandom(bytes, sizeof(bytes));
         return toBase64Url(std::string_view{bytes, sizeof(bytes)});
      }

      std::optional<std::string> getEnv(std::string_view name)
      {
         auto env = Native::session(KvMode::read).open<EnvTable>().get(std::string(name));
         if (env)
            return std::move(env->value);
         return {};
      }

      // ------------------------------------------------------------ host

      // The node's root host if `host` is the admin host of it: x-admin.<root>
      std::optional<std::string> adminRootHost(std::string_view host)
      {
         std::string prefix = XAdmin::service.str() + ".";
         if (!host.starts_with(prefix))
            return {};
         auto rest    = host.substr(prefix.size());
         auto options = XAdmin{}.open<AdminOptionsTable>().get({});
         if (options)
            for (const auto& name : options->hosts)
               if (name == rest)
                  return name;
         return {};
      }

      // Whether `origin` is the origin of the host the request was sent to:
      // https, or http when the host is a localhost name, with the port the
      // request came on. The rule of common-api's fromOwnHost.
      bool isOwnOrigin(const HttpRequest& req, std::string_view origin)
      {
         std::string host = req.host + std::string{hostHeaderPortSuffix(req)};
         if (origin.starts_with("https://"))
            return origin.substr(8) == host;
         if (origin.starts_with("http://") && origin.substr(7) == host)
            return req.host == "localhost" || req.host.ends_with(".localhost");
         return false;
      }

      bool fromOwnOrigin(const HttpRequest& req)
      {
         auto origin = req.getHeader("origin");
         return origin && isOwnOrigin(req, *origin);
      }

      // What only an admin reads or does on the admin host: the answer to
      // one of these is never a page somebody opens by its address.
      bool adminRoute(std::string_view path)
      {
         for (std::string_view prefix : {"/native/", "/services/", "/admin-login/"})
            if (path.starts_with(prefix))
               return true;
         for (std::string_view route :
              {"/config", "/vault", "/admin_login", "/admin_accounts", "/shutdown", "/boot"})
            if (path == route || (path.starts_with(route) && path[route.size()] == '/'))
               return true;
         return false;
      }

      // WHETHER A REQUEST THAT CARRIES THE ADMIN'S COOKIE IS THE ADMIN PAGE'S
      // OWN. A browser sends the cookie with what a page of ANY host of this
      // network asks of the admin host: they are one site to it, and
      // SameSite does not tell them apart. The browser also says where a
      // request came from, and that is what is gone by, for every method:
      //
      //   Sec-Fetch-Site: same-origin   a page of the admin host asked
      //   Sec-Fetch-Site: none          nobody asked: an address typed, a
      //                                 bookmark. Taken only as the opening
      //                                 of a page (a GET that navigates a
      //                                 document), and never for a route
      //                                 that is an admin's (adminRoute)
      //   any other value               another host's page asked: no
      //   no Sec-Fetch-Site             not a browser of today: the Origin
      //                                 has to be there and be the admin
      //                                 host's own
      //
      // An Origin that is there is the admin host's own in every case.
      bool fromAdminPage(const HttpRequest& req)
      {
         auto origin = req.getHeader("origin");
         if (origin && !isOwnOrigin(req, *origin))
            return false;
         auto site = req.getHeader("sec-fetch-site");
         if (!site)
            return origin.has_value();
         if (iequal(*site, "same-origin"))
            return true;
         if (iequal(*site, "none"))
         {
            auto mode = req.getHeader("sec-fetch-mode");
            auto dest = req.getHeader("sec-fetch-dest");
            return req.method == "GET" && mode && iequal(*mode, "navigate") && dest &&
                   iequal(*dest, "document") && !adminRoute(req.path());
         }
         return false;
      }

      // The value of one cookie of the request, if it has it exactly once
      std::optional<std::string> cookieValue(const HttpRequest& req, std::string_view name)
      {
         std::optional<std::string> found;
         for (const auto& header : req.headers)
         {
            if (!header.matches("cookie"))
               continue;
            std::string_view rest{header.value};
            while (!rest.empty())
            {
               auto item = rest.substr(0, rest.find(';'));
               rest.remove_prefix(std::min(rest.size(), item.size() + 1));
               while (!item.empty() && item.front() == ' ')
                  item.remove_prefix(1);
               auto eq = item.find('=');
               if (eq != std::string_view::npos && item.substr(0, eq) == name)
               {
                  if (found)
                     return std::nullopt;
                  found = std::string{item.substr(eq + 1)};
               }
            }
         }
         return found;
      }

      HttpHeader sessionCookie(std::string_view value, std::uint32_t maxAge)
      {
         std::string cookie{cookieName};
         cookie += '=';
         cookie += value;
         cookie += "; Path=/; SameSite=Strict; Secure; Max-Age=" + std::to_string(maxAge);
         cookie += "; HttpOnly";
         return HttpHeader{"Set-Cookie", std::move(cookie)};
      }

      // --------------------------------------------------------- replies

      struct ErrorBody
      {
         std::string error;
         PSIO_REFLECT(ErrorBody, error)
      };

      // Replies are never kept and carry no CORS headers: a page of another
      // origin cannot read them.
      template <typename T>
      HttpReply json(HttpStatus status, const T& value, std::vector<HttpHeader> headers = {})
      {
         headers.push_back({"Cache-Control", "no-store"});
         HttpReply reply{.status      = status,
                         .contentType = "application/json",
                         .headers     = std::move(headers)};
         psio::to_ijson(value, reply.body);
         return reply;
      }

      HttpReply fail(HttpStatus status, std::string_view message)
      {
         return json(status, ErrorBody{std::string{message}});
      }

      template <typename T>
      bool parse(const std::vector<char>& body, T& out)
      {
         return psio::decode_json_checked(psio::ijson{},
                                          std::span<const char>{body.data(), body.size()}, out)
             .ok();
      }

      // ------------------------------------------------------- P-256

      using Curve = Botan::PCurve::PrimeOrderCurve;

      const Curve* curve = nullptr;

      // Botan computes the curve's tables when it is first asked for; that
      // costs several verifications and happens once in a request that
      // enrols or signs in, never in one that only carries a session.
      const Curve& getCurve()
      {
         if (!curve)
            curve = (new std::shared_ptr<const Curve>(Botan::PCurve::PCurveInstance::secp256r1()))
                        ->get();
         return *curve;
      }

      // The point of a passkey's public key: nothing unless `spki` is
      // exactly the DER SubjectPublicKeyInfo of a P-256 key (the fixed
      // encoding verify-r1 accepts, psibase/verifier.hpp) holding an
      // uncompressed point (04 || X || Y, which is what a browser gives)
      // that is on the curve.
      std::optional<Curve::AffinePoint> publicKeyPoint(Bytes spki)
      {
         auto encoded = verifier::ecPoint(spki, KeyType::secp256r1);
         if (encoded.size() != 65 || encoded[0] != 0x04)
            return {};
         return getCurve().deserialize_point_uncompressed(encoded);
      }

      // A DER ECDSA-Sig-Value, SEQUENCE { INTEGER r, INTEGER s }, as
      // r || s with each number in 32 bytes. Only the one DER encoding of
      // two positive numbers below 2^256 is accepted: definite short
      // lengths, no leading zero that is not needed, nothing after the
      // sequence.
      bool parseSignature(Bytes der, std::array<std::uint8_t, 64>& out)
      {
         if (der.size() < 8 || der.size() > 72)
            return false;
         if (der[0] != 0x30 || der[1] != der.size() - 2)
            return false;
         std::size_t pos = 2;
         out.fill(0);
         for (std::size_t n = 0; n < 2; ++n)
         {
            if (der.size() - pos < 2 || der[pos] != 0x02)
               return false;
            std::size_t len = der[pos + 1];
            pos += 2;
            if (len == 0 || len > 33 || der.size() - pos < len)
               return false;
            auto number = der.subspan(pos, len);
            pos += len;
            // Negative
            if (number[0] & 0x80)
               return false;
            if (number[0] == 0 && len > 1)
            {
               // A leading zero is there only to keep the number positive
               if (!(number[1] & 0x80))
                  return false;
               number = number.subspan(1);
            }
            if (number.size() > 32)
               return false;
            std::copy(number.begin(), number.end(),
                      out.begin() + 32 * n + (32 - number.size()));
         }
         return pos == der.size();
      }

      // ECDSA verification of r || s over a 32-byte digest: the steps of
      // verify-r1's `verify`, which says how they correspond to Botan's own
      // ECDSA verification. Unlike a transaction's signature, a passkey's
      // is not required to be in the low-S form (WebAuthn does not).
      bool verify(const Curve::AffinePoint& q, Bytes hash, std::span<const std::uint8_t, 64> signature)
      {
         const Curve& c = getCurve();
         // Each is nothing unless it is in [1, n-1].
         auto r = c.deserialize_scalar(signature.first(32));
         auto s = c.deserialize_scalar(signature.last(32));
         if (!r || !s)
            return false;
         auto m = c.scalar_from_wide_bytes(hash);
         if (!m)
            return false;
         // Nothing here is secret, so the variable-time functions are used.
         auto w     = c.scalar_invert_vartime(*s);
         auto u1    = c.scalar_mul(*m, w);
         auto u2    = c.scalar_mul(*r, w);
         auto table = c.mul2_setup_g(q);
         return c.mul2_vartime_x_mod_order_eq(*table, *r, u1, u2);
      }

      // ----------------------------------------- a secret key's proof

      // THE ONE CHECK OF AN ADMIN'S SECRET KEY (gofractally/psibase#3019):
      // the only place that decides whether a request comes from whoever
      // holds it.
      //
      // The key is 32 bytes that never leave the admin's page. The page
      // makes two things from them, each under a label of its own (the
      // definition, with its numbers, is rust/node/psinode-vault,
      // admin-key-vectors.json): the vault's unlock secret, which comes
      // here in a box only the node opens; and a P-256 sign-in key, whose
      // public half (`spki`) is what is kept of the admin. Neither is the
      // 32 bytes and neither is made from the other, so what is kept here
      // opens nothing in the vault.
      //
      // The proof is that key's signature, r || s, ECDSA with SHA-256, over
      //
      //   "psibase node admin key proof v1" 00 purpose 00 host 00
      //   challenge 00 SHA-256(box)
      //
      // `purpose`: "enroll" or "sign-in". `host`: the admin host the
      // request came to, without port. `challenge`: the one-time challenge
      // as it was sent, text. `box`: the bytes of the unlock secret's box
      // in the same request (nothing, if it has none). A proof is therefore
      // good for one challenge of this node, for the one thing it was
      // given for, and with the one box it came with: taken from the wire,
      // it serves nobody for anything else.
      bool keyProofHolds(Bytes            spki,
                         std::string_view purpose,
                         std::string_view host,
                         std::string_view challenge,
                         std::string_view box,
                         Bytes            signature)
      {
         if (signature.size() != keySignature)
            return false;
         auto point = publicKeyPoint(spki);
         if (!point)
            return false;
         std::string message{keyProofLabel};
         message += '\0';
         message += purpose;
         message += '\0';
         message += host;
         message += '\0';
         message += challenge;
         message += '\0';
         auto boxHash = hashOf(box);
         message.append(reinterpret_cast<const char*>(boxHash.data()), boxHash.size());
         auto digest = hashOf(message);
         return verify(*point, Bytes{digest.data(), digest.size()},
                       std::span<const std::uint8_t, 64>{signature.data(), keySignature});
      }

      // ----------------------------------------------------- enrolment

      enum class Arming
      {
         armed,
         unset,
         tooShort,
         tooLong,
         spent,
         enrolled,
         triesUsed,
      };

      struct Enrolment
      {
         Arming      state    = Arming::unset;
         bool        enrolled = false;
         // The admin is a secret key, not a passkey
         bool        key      = false;
         // Of the password in the environment, when one of usable length is set
         Checksum256 passwordHash{};
      };

      Enrolment enrolment()
      {
         Enrolment result;
         auto      service = XAdmin{};
         auto      admin   = service.open<AdminPasskeyTable>().get({});
         result.enrolled   = admin.has_value();
         result.key        = admin && admin->kind == AdminPasskeyRow::key;
         auto password     = getEnv(passwordVariable);
         if (!password || password->empty())
            result.state = Arming::unset;
         else if (password->size() < minPassword)
            result.state = Arming::tooShort;
         else if (password->size() > maxPassword)
            result.state = Arming::tooLong;
         else
         {
            result.passwordHash = hashOf(*password);
            auto spent          = service.open<AdminEnrollSpentTable>().get({});
            auto tries          = service.open<AdminEnrollTriesTable>().get({});
            if (spent && spent->passwordHash == hexOf(result.passwordHash))
               result.state = Arming::spent;
            else if (tries && tries->wrong >= maxWrongTries)
               result.state = Arming::triesUsed;
            else
               result.state = Arming::armed;
         }
         if (result.enrolled)
            result.state = Arming::enrolled;
         return result;
      }

      // Require the vault's explicit test-mode marker, not just a local host or socket.
      // Never replace passkey sign-in or compete with an enrolment password.
      std::optional<Checksum256> devPasswordHash()
      {
         auto service = XAdmin{};
         auto run     = service.open<AdminRunTable>().get({});
         if (!run || !run->development || service.open<AdminPasskeyTable>().get({}))
            return {};
         if (auto enrol = getEnv(passwordVariable); enrol && !enrol->empty())
            return {};
         auto password = getEnv(devPasswordVariable);
         if (!password || password->size() < minPassword || password->size() > maxPassword)
            return {};
         return hashOf(*password);
      }

      // ---------------------------------------------------- challenges

      // A CHALLENGE THAT WAS ISSUED IS NEVER PUSHED OUT BY ANOTHER. Beginning
      // a sign-in needs no authority, so whoever likes begins as many as
      // they like; a begin beyond `maxChallenges` in the life of one is
      // REFUSED, and the ones before it stand: a person who began a sign-in
      // finishes it, whatever others do meanwhile.
      //
      // What counts is every challenge that has not expired, used or not
      // (takeChallenge keeps a used one's record): the node's vault gives a
      // challenge of its own with each, keeps the last sixteen of those,
      // and drops the oldest for a seventeenth. Its record of a sign-in
      // stays among them only if fewer than sixteen were asked of it since,
      // which is so while no more than sixteen are issued here in the life
      // of one. (So the count is taken BEFORE the vault is asked: roomFor.)
      //
      // What is left to somebody who keeps beginning: while sixteen of
      // theirs have not expired (two minutes each), nobody BEGINS a
      // sign-in, the admin included. It ends two minutes after they stop.

      // Call in a subjective transaction. Expired challenges go. How many
      // have not, and when the first of them does.
      struct Outstanding
      {
         std::size_t  count = 0;
         std::int64_t first = 0;
      };
      Outstanding outstanding(AdminChallengeTable& table, std::int64_t now)
      {
         std::vector<AdminChallengeRow> rows;
         for (auto existing : table.getIndex<0>())
            rows.push_back(std::move(existing));
         Outstanding result;
         for (const auto& existing : rows)
         {
            if (existing.expires <= now)
               table.remove(existing);
            else
            {
               if (result.count == 0 || existing.expires < result.first)
                  result.first = existing.expires;
               ++result.count;
            }
         }
         return result;
      }

      // Whether one more challenge may be issued now; if not, in how many
      // seconds one may.
      std::optional<std::uint32_t> waitForRoom()
      {
         auto        now   = nowUs();
         auto        table = XAdmin{}.open<AdminChallengeTable>();
         Outstanding have;
         PSIBASE_SUBJECTIVE_TX
         {
            have = outstanding(table, now);
         }
         if (have.count < maxChallenges)
            return {};
         return static_cast<std::uint32_t>((have.first - now + second - 1) / second);
      }

      HttpReply tooManyBegun(std::uint32_t seconds)
      {
         auto reply = fail(HttpStatus::tooManyRequests,
                           "Too many sign-ins were begun in the last minutes. Try again in " +
                               std::to_string(seconds) + " seconds.");
         reply.headers.push_back({"Retry-After", std::to_string(seconds)});
         return reply;
      }

      // Nothing if no more may be outstanding (see above): ask waitForRoom
      // first, before anything is asked of the vault.
      std::optional<std::string> issueChallenge(std::uint8_t      purpose,
                                                std::int64_t      lifetime,
                                                std::vector<char> vaultNonce = {})
      {
         auto              now = nowUs();
         AdminChallengeRow row{.challenge  = randomBase64Url(),
                               .purpose    = purpose,
                               .expires    = now + lifetime,
                               .issued     = now,
                               .vaultNonce = std::move(vaultNonce)};
         auto              table = XAdmin{}.open<AdminChallengeTable>();
         bool              room  = false;
         PSIBASE_SUBJECTIVE_TX
         {
            room = outstanding(table, now).count < maxChallenges;
            if (room)
               table.put(row);
         }
         if (!room)
            return {};
         return row.challenge;
      }

      // The challenge, if it was issued for this purpose, has not expired
      // and was not presented before. Either way it is used afterwards: a
      // challenge is good once. Its record stays until it expires: what was
      // issued lately is what is counted (above).
      std::optional<AdminChallengeRow> takeChallenge(std::string_view challenge,
                                                     std::uint8_t     purpose)
      {
         if (challenge.empty() || challenge.size() > 64)
            return {};
         std::optional<AdminChallengeRow> result;
         auto                             now   = nowUs();
         auto                             table = XAdmin{}.open<AdminChallengeTable>();
         PSIBASE_SUBJECTIVE_TX
         {
            result = table.get(std::string(challenge));
            if (result && !result->used)
            {
               auto spent = *result;
               spent.used = true;
               table.put(spent);
            }
            else
               result.reset();
            if (result && (result->purpose != purpose || result->expires <= now))
               result.reset();
         }
         return result;
      }

      // ------------------------------------------------------ sessions

      std::string sessionId(std::string_view cookie)
      {
         return hexOf(hashOf(cookie));
      }

      using ChainTokens = std::vector<AdminChainTokenRow>;

      bool chainExists()
      {
         auto mode   = KvMode::read;
         auto prefix = std::span<const char>();
         auto native = Native::Tables{to<XDb>().open(DbId::native, prefix, mode), mode};
         auto row    = native.open<StatusTable>().get({});
         return row && row->head;
      }

      // Has r-transact retire chain tokens that are still good. Not in a
      // subjective transaction.
      void retire(const ChainTokens& tokens)
      {
         auto now = nowUs() / second;
         bool any = std::ranges::any_of(tokens, [&](const auto& t) { return t.exp >= now; });
         if (!any || !chainExists())
            return;
         for (const auto& token : tokens)
            if (token.exp >= now)
               to<SystemService::RTransact>().retireLogin(token.id, token.exp);
      }

      // Call in a subjective transaction. Removes what a session was
      // given: its tokens for the other local services, and the record of
      // its chain tokens, which are added to `retired` for `retire`.
      void forgetTokens(const std::string& session, ChainTokens& retired)
      {
         auto                       service = XAdmin{};
         auto                       tokens  = service.open<AdminTokenTable>();
         std::vector<AdminTokenRow> mine;
         for (auto row : tokens.getIndex<0>())
            if (row.session == session)
               mine.push_back(std::move(row));
         for (const auto& row : mine)
            tokens.remove(row);
         auto        chain = service.open<AdminChainTokenTable>();
         ChainTokens given;
         for (auto row : chain.getIndex<0>())
            if (row.session == session)
               given.push_back(std::move(row));
         for (auto& row : given)
         {
            chain.remove(row);
            retired.push_back(std::move(row));
         }
      }

      // Call in a subjective transaction. Expired sessions go; if as many
      // as may exist remain, the oldest go too, and what they were given
      // with them.
      void putSession(AdminSessionTable&     table,
                      const AdminSessionRow& row,
                      std::int64_t           now,
                      ChainTokens&           retired)
      {
         std::vector<AdminSessionRow> rows;
         for (auto existing : table.getIndex<0>())
            rows.push_back(std::move(existing));
         std::ranges::sort(rows, {}, &AdminSessionRow::created);
         std::size_t live = 0;
         for (const auto& existing : rows)
            if (existing.expires > now)
               ++live;
         for (const auto& existing : rows)
         {
            if (existing.expires <= now)
            {
               table.remove(existing);
               forgetTokens(existing.id, retired);
            }
            else if (live >= maxSessions)
            {
               table.remove(existing);
               forgetTokens(existing.id, retired);
               --live;
            }
         }
         table.put(row);
      }

      // `credential`: the passkey id (of a secret key, its identifier), or empty for a development password session
      AdminSessionRow newSession(std::string_view  cookie,
                                 std::int64_t      now,
                                 std::vector<char> credential)
      {
         return {.id         = sessionId(cookie),
                 .expires    = now + static_cast<std::int64_t>(sessionSeconds) * second,
                 .created    = now,
                 .credential = std::move(credential)};
      }

      std::optional<AdminSessionRow> liveSession(const HttpRequest& req)
      {
         auto cookie = cookieValue(req, cookieName);
         // 32 bytes in base64url
         if (!cookie || cookie->size() != 43)
            return {};
         auto row = XAdmin{}.open<AdminSessionTable>().get(sessionId(*cookie));
         if (row && row->expires > nowUs())
            return row;
         return {};
      }

      bool hasSession(const HttpRequest& req)
      {
         return liveSession(req).has_value();
      }

      // -------------------------------------------------------- tokens

      // The admin host's own origin, as a request to another host of the
      // node would name it: x-admin.<root> where the request's host is
      // <service>.<root> and <root> is a configured host, with the port
      // the request came on; https, or http when that host is a localhost
      // name (the rule of isOwnOrigin). Nothing for the admin host itself
      // and for a host that is not a service's.
      bool isAdminOriginFor(const HttpRequest& req, std::string_view origin)
      {
         auto dot = req.host.find('.');
         if (dot == std::string::npos || dot == 0)
            return false;
         std::string_view label = std::string_view{req.host}.substr(0, dot);
         std::string_view root  = std::string_view{req.host}.substr(dot + 1);
         if (label == XAdmin::service.str())
            return false;
         auto options = XAdmin{}.open<AdminOptionsTable>().get({});
         if (!options || std::ranges::none_of(options->hosts,
                                              [&](const std::string& name) { return name == root; }))
            return false;
         std::string adminHost = XAdmin::service.str() + "." + std::string{root};
         std::string expected  = adminHost + std::string{hostHeaderPortSuffix(req)};
         if (origin.starts_with("https://"))
            return origin.substr(8) == expected;
         if (origin.starts_with("http://") && origin.substr(7) == expected)
            return adminHost.ends_with(".localhost");
         return false;
      }

      // The `padm.` token a request presents, if it presents exactly one
      std::optional<std::string> presentedToken(const HttpRequest& req)
      {
         std::optional<std::string> found;
         for (const auto& header : req.headers)
         {
            if (!header.matches("authorization"))
               continue;
            std::string_view value{header.value};
            if (value.size() < 7 || !iequal(value.substr(0, 7), "bearer "))
               continue;
            value.remove_prefix(7);
            if (!value.starts_with(tokenPrefix))
               continue;
            value.remove_prefix(tokenPrefix.size());
            // 32 bytes in base64url
            if (found || value.size() != 43)
               return {};
            found = std::string{value};
         }
         return found;
      }

      bool tokenIsLive(std::string_view token)
      {
         auto service = XAdmin{};
         auto row     = service.open<AdminTokenTable>().get(hexOf(hashOf(token)));
         auto now     = nowUs();
         if (!row || row->expires <= now)
            return false;
         if (row->session.empty())
            return true;
         // A token lives no longer than the session it was given to
         auto session = service.open<AdminSessionTable>().get(row->session);
         return session && session->expires > now;
      }

      // ------------------------------------------------- the assertion

      // What a browser writes in clientDataJSON; other members are skipped
      struct ClientData
      {
         std::string         type;
         std::string         challenge;
         std::string         origin;
         std::optional<bool> crossOrigin;
         PSIO_REFLECT(ClientData, type, challenge, origin, crossOrigin)
      };

      // The checks that enrolment and sign-in share. `clientData` and
      // `authData` are the decoded bytes. Returns what is wrong, or nothing.
      std::optional<std::string_view> checkCeremony(const HttpRequest& req,
                                                    std::string_view   type,
                                                    std::string_view   challenge,
                                                    std::string_view   clientData,
                                                    std::string_view   authData)
      {
         ClientData client;
         if (!psio::decode_json_checked(psio::ijson{},
                                        std::span<const char>{clientData.data(), clientData.size()},
                                        client)
                  .ok())
            return "clientDataJSON is not what a browser writes";
         if (client.type != type)
            return "Wrong ceremony type";
         if (client.challenge != challenge)
            return "The challenge is not the one that was signed";
         if (!isOwnOrigin(req, client.origin))
            return "The passkey was used on another origin";
         if (client.crossOrigin.value_or(false))
            return "The passkey was used inside another site's page";
         auto data = bytesOf(authData);
         if (data.size() < 37)
            return "authenticatorData is too short";
         // The relying party is the admin host, without port
         auto rpIdHash = hashOf(req.host);
         if (!std::equal(rpIdHash.begin(), rpIdHash.end(), data.begin()))
            return "The passkey is for another host";
         if ((data[32] & (userPresent | userVerified)) != (userPresent | userVerified))
            return "The user was not verified";
         return {};
      }

      std::optional<std::string> decode(std::string_view text, std::size_t maxBytes)
      {
         // 4 characters for every 3 bytes
         if (text.size() > (maxBytes * 4 + 2) / 3)
            return {};
         auto result = tryFromBase64Url(text);
         if (result && result->size() > maxBytes)
            return {};
         return result;
      }

      // ---------------------------------------------------- the routes

      struct StateReply
      {
         bool        enrolled   = false;
         bool        armed      = false;
         bool        devPassword = false;
         // The admin is a secret key, not a passkey. That and no more:
         // nothing that is made from the key is said here.
         bool        keyAdmin   = false;
         bool        signedIn   = false;
         bool        authorized = false;
         std::string rpId;
         std::string rootHost;
         PSIO_REFLECT(StateReply,
                      enrolled,
                      armed,
                      devPassword,
                      keyAdmin,
                      signedIn,
                      authorized,
                      rpId,
                      rootHost)
      };

      struct SignedInReply
      {
         bool signedIn = true;
         PSIO_REFLECT(SignedInReply, signedIn)
      };

      // A sign-in with the passkey. `vault` is what the node's vault said
      // of it: "made" (the node had no vault; it has one now and this
      // passkey unlocks it), "unlocked", "waiting" (the passkey is recorded
      // and unlocks nothing until an admin whose passkey does approves
      // it), "no-prf" (the page sent no box: the passkey gave it no
      // secret), or the vault's refusal, a sentence.
      struct PasskeySignedInReply
      {
         bool        signedIn = true;
         std::string vault;
         PSIO_REFLECT(PasskeySignedInReply, signedIn, vault)
      };

      // The vault's challenge: a P-256 key of the node's (65 bytes,
      // uncompressed) and a nonce (32 bytes), both base64url. Good once,
      // for five minutes (the vault's rule).
      struct VaultChallenge
      {
         std::string publicKey;
         std::string nonce;
         PSIO_REFLECT(VaultChallenge, publicKey, nonce)
      };

      struct PasswordRequest
      {
         std::string password;
         PSIO_REFLECT(PasswordRequest, password)
      };

      struct UserEntity
      {
         std::string id;
         std::string name;
         PSIO_REFLECT(UserEntity, id, name)
      };

      struct CredentialParam
      {
         std::string  type;
         std::int32_t alg = 0;
         PSIO_REFLECT(CredentialParam, type, alg)
      };

      struct EnrollBeginReply
      {
         std::string                  challenge;
         std::string                  rpId;
         std::string                  rpName;
         UserEntity                   user;
         std::vector<CredentialParam> pubKeyCredParams;
         std::uint32_t                timeout = 0;
         // As a sign-in's: a passkey that gives its secret when it is made
         // unlocks the vault with the enrolment, in one touch
         std::optional<VaultChallenge> vault;
         PSIO_REFLECT(EnrollBeginReply,
                      challenge,
                      rpId,
                      rpName,
                      user,
                      pubKeyCredParams,
                      timeout,
                      vault)
      };

      struct EnrollFinishRequest
      {
         std::string  challenge;
         std::string  credentialId;
         std::string  clientDataJSON;
         std::string  authenticatorData;
         std::string  publicKey;
         std::int32_t algorithm = 0;
         // The new passkey's unlock secret in a box to the key of the
         // challenge's `vault`, if the passkey gave its secret at its making
         std::optional<std::string> box;
         PSIO_REFLECT(EnrollFinishRequest,
                      challenge,
                      credentialId,
                      clientDataJSON,
                      authenticatorData,
                      publicKey,
                      algorithm,
                      box)
      };

      struct BeginReply
      {
         std::string              challenge;
         std::string              rpId;
         std::vector<std::string> credentialIds;
         std::uint32_t            timeout = 0;
         // Nothing if the node's vault gave no challenge
         std::optional<VaultChallenge> vault;
         PSIO_REFLECT(BeginReply, challenge, rpId, credentialIds, timeout, vault)
      };

      struct FinishRequest
      {
         std::string challenge;
         std::string credentialId;
         std::string clientDataJSON;
         std::string authenticatorData;
         std::string signature;
         // The passkey's unlock secret in a box to the key of the
         // challenge's `vault`; absent if the passkey gave no secret
         std::optional<std::string> box;
         PSIO_REFLECT(FinishRequest,
                      challenge,
                      credentialId,
                      clientDataJSON,
                      authenticatorData,
                      signature,
                      box)
      };

      // What a secret key's `begin` answers, for a set-up and for a
      // sign-in: the one-time challenge, the admin host, and the vault's
      // challenge. NOTHING THAT IS MADE FROM THE KEY: the page makes the
      // public key and the identifier from the key it is given, and nobody
      // else is to have them.
      struct KeyBeginReply
      {
         std::string challenge;
         std::string rpId;
         // Nothing if the node's vault gave no challenge
         std::optional<VaultChallenge> vault;
         PSIO_REFLECT(KeyBeginReply, challenge, rpId, vault)
      };

      struct KeyEnrollFinishRequest
      {
         std::string challenge;
         // The sign-in key's public half: DER SubjectPublicKeyInfo, base64url
         std::string publicKey;
         // The proof: r || s, base64url (keyProofHolds)
         std::string signature;
         // The key's unlock secret in a box to the key of the challenge's `vault`
         std::optional<std::string> box;
         PSIO_REFLECT(KeyEnrollFinishRequest, challenge, publicKey, signature, box)
      };

      struct KeyFinishRequest
      {
         std::string                challenge;
         std::string                signature;
         std::optional<std::string> box;
         PSIO_REFLECT(KeyFinishRequest, challenge, signature, box)
      };

      // ------------------------------------------------------ the vault

      using NodeVault::vaultCall;

      std::vector<char> bytesFrom(std::string_view s)
      {
         return {s.begin(), s.end()};
      }

      // A challenge of the vault's: its nonce names it, and it is good
      // once, for five minutes. Nothing if the vault gave none.
      struct IssuedVaultChallenge
      {
         std::vector<char> point;
         std::vector<char> nonce;
         VaultChallenge    json() const
         {
            return {toBase64Url(std::string_view{point.data(), point.size()}),
                    toBase64Url(std::string_view{nonce.data(), nonce.size()})};
         }
      };
      // `touch`: for an admin's touch (approve, remove), which the vault
      // keeps apart from a sign-in's: one is not taken for the other, and
      // sign-in challenges, which anybody may ask for, do not push out a
      // touch's.
      std::optional<IssuedVaultChallenge> vaultChallenge(bool touch = false)
      {
         auto reply = vaultCall({.method = "challenge", .text = touch ? "touch" : ""});
         if (reply.error || reply.bytes.size() != vaultPoint + vaultNonce)
            return {};
         return IssuedVaultChallenge{
             {reply.bytes.begin(), reply.bytes.begin() + vaultPoint},
             {reply.bytes.begin() + vaultPoint, reply.bytes.end()}};
      }

      // A touch of the passkey `credential`, as the vault takes one: the
      // credential's id in hex, the nonce of a challenge of the vault's,
      // and the passkey's unlock secret in a box to that challenge's key.
      NodeVault::Request touched(std::string_view         method,
                                 const std::vector<char>& credential,
                                 std::vector<char>        nonce,
                                 std::vector<char>        box)
      {
         return {.method     = std::string{method},
                 .passphrase = hexOf(std::span<const char>{credential}),
                 .file       = std::move(box),
                 .entropy    = std::move(nonce)};
      }

      HttpReply state(const HttpRequest&           req,
                      const std::string&           rootHost,
                      const std::function<bool()>& authorized)
      {
         auto enrol = enrolment();
         return json(HttpStatus::ok, StateReply{.enrolled   = enrol.enrolled,
                                                .armed      = enrol.state == Arming::armed,
                                                .devPassword = devPasswordHash().has_value(),
                                                .keyAdmin   = enrol.key,
                                                .signedIn   = hasSession(req),
                                                .authorized = authorized(),
                                                .rpId       = req.host,
                                                .rootHost   = rootHost});
      }

      HttpReply devSignIn(const HttpRequest& req)
      {
         auto expected = devPasswordHash();
         if (!expected)
            return fail(HttpStatus::forbidden, "Development password login is disabled");
         PasswordRequest body;
         if (req.body.size() > maxPasswordBody || !parse(req.body, body) ||
             body.password.size() > maxPassword)
            return fail(HttpStatus::badRequest, "Expected {\"password\": \"...\"}");

         auto        service  = XAdmin{};
         auto        tries    = service.open<AdminDevTriesTable>();
         auto        sessions = service.open<AdminSessionTable>();
         auto        cookie   = randomBase64Url();
         auto        now      = nowUs();
         bool        correct  = sameHash(hashOf(body.password), *expected);
         bool        locked   = false;
         ChainTokens retired;
         PSIBASE_SUBJECTIVE_TX
         {
            retired.clear();
            auto row = tries.get({}).value_or(AdminDevTriesRow{});
            locked   = row.wrong >= maxWrongTries;
            if (!locked && correct)
            {
               if (row.wrong)
                  tries.remove(row);
               putSession(sessions, newSession(cookie, now, {}), now, retired);
            }
            else if (!locked)
            {
               ++row.wrong;
               tries.put(row);
            }
         }
         if (locked)
            return fail(HttpStatus::forbidden, "Too many attempts. Restart the test node to try again.");
         if (!correct)
            return fail(HttpStatus::forbidden, "Wrong password");
         retire(retired);
         return json(HttpStatus::ok, SignedInReply{}, {sessionCookie(cookie, sessionSeconds)});
      }

      // THE ONE-TIME PASSWORD, as either way of setting the admin up asks
      // for it (a passkey's enrolment; `forKey`: a secret key's): what the
      // request is answered if it may not go on, or nothing if the password
      // is the node's and unspent. A wrong one is counted in THE ONE COUNT
      // BOTH WAYS SHARE (AdminEnrollTriesTable): five wrong tries in all
      // close both until the node starts again, not five for each.
      std::optional<HttpReply> passwordRefused(const HttpRequest& req, bool forKey)
      {
         PasswordRequest body;
         if (req.body.size() > maxPasswordBody || !parse(req.body, body) ||
             body.password.size() > maxPassword)
            return fail(HttpStatus::badRequest, "Expected {\"password\": \"...\"}");
         auto enrol = enrolment();
         if (enrol.state == Arming::enrolled)
         {
            if (enrol.key)
               return fail(HttpStatus::conflict, forKey ? adminIsSetUp : adminIsKey);
            return fail(HttpStatus::conflict,
                        forKey ? adminIsPasskey : std::string_view{"A passkey is already enrolled"});
         }
         if (enrol.state != Arming::armed)
            return fail(HttpStatus::conflict, "Enrolment is not armed");
         if (!sameHash(hashOf(body.password), enrol.passwordHash))
         {
            auto table = XAdmin{}.open<AdminEnrollTriesTable>();
            PSIBASE_SUBJECTIVE_TX
            {
               auto row = table.get({}).value_or(AdminEnrollTriesRow{});
               if (row.wrong < maxWrongTries)
                  ++row.wrong;
               table.put(row);
            }
            return fail(HttpStatus::forbidden, "Wrong password");
         }
         return {};
      }

      HttpReply enrollBegin(const HttpRequest& req, const std::string& rootHost)
      {
         if (auto refused = passwordRefused(req, false))
            return std::move(*refused);
         if (auto wait = waitForRoom())
            return tooManyBegun(*wait);
         auto                          vault = vaultChallenge();
         std::optional<VaultChallenge> shown;
         if (vault)
            shown = vault->json();
         auto challenge = issueChallenge(AdminChallengeRow::enroll, enrollChallengeUs,
                                         vault ? vault->nonce : std::vector<char>{});
         if (!challenge)
            return tooManyBegun(1);
         return json(HttpStatus::ok,
                     EnrollBeginReply{
                         .challenge = std::move(*challenge),
                         .rpId      = req.host,
                         .rpName    = rootHost + " node admin",
                         .user      = UserEntity{toBase64Url(adminName), std::string{adminName}},
                         .pubKeyCredParams = std::vector<CredentialParam>{
                             CredentialParam{"public-key", es256}},
                         .timeout          = 300000,
                         .vault            = std::move(shown)});
      }

      HttpReply enrollFinish(const HttpRequest& req)
      {
         auto bad = [](std::string_view message) { return fail(HttpStatus::badRequest, message); };
         EnrollFinishRequest body;
         if (req.body.size() > maxFinishBody || !parse(req.body, body))
            return bad("Not an enrolment");
         auto challenge = takeChallenge(body.challenge, AdminChallengeRow::enroll);
         if (!challenge)
            return bad("The challenge was not issued for enrolment, was used, or has expired");
         if (body.algorithm != es256)
            return bad("Only ES256 passkeys are accepted");
         std::optional<std::string> box;
         if (body.box)
         {
            box = decode(*body.box, maxBox);
            if (!box)
               return bad("A field is not base64url or is too long");
         }
         auto credentialId = decode(body.credentialId, maxCredentialId);
         auto clientData   = decode(body.clientDataJSON, maxClientData);
         auto authData     = decode(body.authenticatorData, maxAuthData);
         auto publicKey    = decode(body.publicKey, 128);
         if (!credentialId || credentialId->empty() || !clientData || !authData || !publicKey)
            return bad("A field is not base64url or is too long");
         if (auto wrong =
                 checkCeremony(req, "webauthn.create", body.challenge, *clientData, *authData))
            return bad(*wrong);
         if (!publicKeyPoint(bytesOf(*publicKey)))
            return bad("The public key is not a P-256 key");

         auto enrol = enrolment();
         if (enrol.state != Arming::armed)
            return bad("Enrolment is not armed");

         auto            now    = nowUs();
         auto            cookie = randomBase64Url();
         AdminPasskeyRow passkey{
             .credentialId = std::vector<char>(credentialId->begin(), credentialId->end()),
             .publicKey    = std::vector<char>(publicKey->begin(), publicKey->end()),
             .created      = now};
         bool            stored   = false;
         ChainTokens     retired;
         auto            service  = XAdmin{};
         auto            passkeys = service.open<AdminPasskeyTable>();
         auto            spent    = service.open<AdminEnrollSpentTable>();
         auto            sessions = service.open<AdminSessionTable>();
         PSIBASE_SUBJECTIVE_TX
         {
            // Two enrolments at once: the first one stands
            retired.clear();
            stored = !passkeys.get({}).has_value();
            if (stored)
            {
               passkeys.put(passkey);
               spent.put(AdminEnrollSpentRow{hexOf(enrol.passwordHash)});
               putSession(sessions, newSession(cookie, now, passkey.credentialId), now, retired);
            }
         }
         retire(retired);
         if (!stored)
            return bad("A passkey is already enrolled");
         // The passkey that was just enrolled, by the one-time password,
         // presents its unlock secret with the enrolment where it gave the
         // page one at its making: the vault is handed it as at a sign-in
         // (one touch instead of two). Without a box the vault is not
         // asked, and the page signs in with the passkey next.
         if (box && !challenge->vaultNonce.empty())
         {
            auto request = touched("unlock", passkey.credentialId, challenge->vaultNonce,
                                   bytesFrom(*box));
            request.name = std::string{adminName};
            auto answer  = vaultCall(request);
            return json(HttpStatus::ok,
                        PasskeySignedInReply{.vault = answer.error ? *answer.error : answer.text},
                        {sessionCookie(cookie, sessionSeconds)});
         }
         return json(HttpStatus::ok, SignedInReply{}, {sessionCookie(cookie, sessionSeconds)});
      }

      HttpReply signInBegin(const HttpRequest& req)
      {
         auto passkey = XAdmin{}.open<AdminPasskeyTable>().get({});
         if (!passkey)
            return fail(HttpStatus::conflict, "No passkey is enrolled");
         // (Before anything is said of the admin: this answer would name
         // its identifier.)
         if (passkey->kind == AdminPasskeyRow::key)
            return fail(HttpStatus::conflict, adminIsKey);
         // The vault's challenge goes with the sign-in's: the record of
         // the one holds the nonce of the other, so the box a sign-in
         // brings is opened with the key that was given for that sign-in.
         if (auto wait = waitForRoom())
            return tooManyBegun(*wait);
         auto                          vault = vaultChallenge();
         std::optional<VaultChallenge> shown;
         if (vault)
            shown = vault->json();
         auto challenge = issueChallenge(AdminChallengeRow::signIn, signInChallengeUs,
                                         vault ? vault->nonce : std::vector<char>{});
         if (!challenge)
            return tooManyBegun(1);
         return json(
             HttpStatus::ok,
             BeginReply{.challenge = std::move(*challenge),
                        .rpId      = req.host,
                        .credentialIds = std::vector<std::string>{toBase64Url(std::string_view{
                            passkey->credentialId.data(), passkey->credentialId.size()})},
                        .timeout       = 120000,
                        .vault         = std::move(shown)});
      }

      HttpReply signInFinish(const HttpRequest& req)
      {
         auto refuse = [](std::string_view message)
         { return fail(HttpStatus::forbidden, message); };
         if (auto admin = XAdmin{}.open<AdminPasskeyTable>().get({});
             admin && admin->kind == AdminPasskeyRow::key)
            return fail(HttpStatus::conflict, adminIsKey);
         FinishRequest body;
         if (req.body.size() > maxFinishBody || !parse(req.body, body))
            return refuse("Not a sign-in");
         auto challenge = takeChallenge(body.challenge, AdminChallengeRow::signIn);
         if (!challenge)
            return refuse("The challenge was not issued for sign-in, was used, or has expired");
         auto credentialId = decode(body.credentialId, maxCredentialId);
         auto clientData   = decode(body.clientDataJSON, maxClientData);
         auto authData     = decode(body.authenticatorData, maxAuthData);
         auto signature    = decode(body.signature, maxSignature);
         std::optional<std::string> box;
         if (body.box)
         {
            box = decode(*body.box, maxBox);
            if (!box)
               return refuse("A field is not base64url or is too long");
         }
         if (!credentialId || !clientData || !authData || !signature)
            return refuse("A field is not base64url or is too long");
         if (auto wrong = checkCeremony(req, "webauthn.get", body.challenge, *clientData, *authData))
            return refuse(*wrong);

         auto service = XAdmin{};
         auto passkey = service.open<AdminPasskeyTable>().get({});
         if (!passkey)
            return refuse("No passkey is enrolled");
         if (!std::ranges::equal(*credentialId, passkey->credentialId))
            return refuse("Not the enrolled passkey");
         auto point = publicKeyPoint(bytesOf(passkey->publicKey));
         if (!point)
            return refuse("The enrolled key cannot be used");
         std::array<std::uint8_t, 64> rs;
         if (!parseSignature(bytesOf(*signature), rs))
            return refuse("The signature is not a DER ECDSA signature");
         // ES256 over authenticatorData || SHA-256(clientDataJSON)
         auto        clientHash = hashOf(*clientData);
         std::string message    = *authData;
         message.append(reinterpret_cast<const char*>(clientHash.data()), clientHash.size());
         auto digest = hashOf(message);
         if (!verify(*point, Bytes{digest.data(), digest.size()}, rs))
            return refuse("The signature does not verify");

         auto        now      = nowUs();
         auto        cookie   = randomBase64Url();
         auto        sessions = service.open<AdminSessionTable>();
         ChainTokens retired;
         PSIBASE_SUBJECTIVE_TX
         {
            retired.clear();
            putSession(sessions, newSession(cookie, now, passkey->credentialId), now, retired);
         }
         retire(retired);

         // The assertion is this passkey's: its unlock secret goes to the
         // vault, in the box, with the nonce that was kept for this
         // sign-in. Whatever the vault says, the admin is signed in.
         PasskeySignedInReply reply;
         if (challenge->vaultNonce.empty())
            reply.vault = "the node's vault gave no challenge for this sign-in";
         else if (!box)
            reply.vault = "no-prf";
         else
         {
            auto request = touched("unlock", passkey->credentialId, challenge->vaultNonce,
                                   bytesFrom(*box));
            request.name = std::string{adminName};
            auto answer  = vaultCall(request);
            reply.vault  = answer.error ? *answer.error : answer.text;
         }
         return json(HttpStatus::ok, reply, {sessionCookie(cookie, sessionSeconds)});
      }

      // ------------------------------------- an admin who is a secret key

      // The one-time challenge of a secret key's set-up or sign-in, with
      // the vault's, as a passkey's `begin` gives them.
      HttpReply keyBegun(const HttpRequest& req, std::uint8_t purpose, std::int64_t lifetime)
      {
         if (auto wait = waitForRoom())
            return tooManyBegun(*wait);
         auto                          vault = vaultChallenge();
         std::optional<VaultChallenge> shown;
         if (vault)
            shown = vault->json();
         auto challenge =
             issueChallenge(purpose, lifetime, vault ? vault->nonce : std::vector<char>{});
         if (!challenge)
            return tooManyBegun(1);
         return json(HttpStatus::ok, KeyBeginReply{.challenge = std::move(*challenge),
                                                   .rpId      = req.host,
                                                   .vault     = std::move(shown)});
      }

      // POST /admin-login/key/enroll/begin {"password"}: the one-time
      // password, as a passkey's enrolment asks for it (passwordRefused:
      // the same password, the same count of wrong tries). A right one is
      // answered with a challenge and is not spent by that.
      HttpReply keyEnrollBegin(const HttpRequest& req)
      {
         if (auto refused = passwordRefused(req, true))
            return std::move(*refused);
         return keyBegun(req, AdminChallengeRow::keyEnroll, enrollChallengeUs);
      }

      // POST /admin-login/key/enroll/finish {"challenge", "publicKey",
      // "signature", "box"?}: the node's admin becomes this key. What is
      // kept is the sign-in key's public half and its hash; the one-time
      // password is spent; the visitor is signed in; and the vault is
      // handed the box, as at a passkey's enrolment. The proof is checked
      // first: whoever sets a key up holds it, and made this box for this
      // request.
      HttpReply keyEnrollFinish(const HttpRequest& req)
      {
         auto bad = [](std::string_view message) { return fail(HttpStatus::badRequest, message); };
         {
            auto enrol = enrolment();
            if (enrol.state == Arming::enrolled)
               return fail(HttpStatus::conflict, enrol.key ? adminIsSetUp : adminIsPasskey);
         }
         KeyEnrollFinishRequest body;
         if (req.body.size() > maxFinishBody || !parse(req.body, body))
            return bad("Expected {\"challenge\", \"publicKey\", \"signature\"} and the box");
         auto challenge = takeChallenge(body.challenge, AdminChallengeRow::keyEnroll);
         if (!challenge)
            return bad("The challenge was not given for setting up a secret key, was used, or "
                       "has expired");
         std::optional<std::string> box;
         if (body.box)
         {
            box = decode(*body.box, maxBox);
            if (!box)
               return bad("A field is not base64url or is too long");
         }
         auto publicKey = decode(body.publicKey, 128);
         auto signature = decode(body.signature, keySignature);
         if (!publicKey || !signature)
            return bad("A field is not base64url or is too long");
         if (!publicKeyPoint(bytesOf(*publicKey)))
            return bad("The public key is not a P-256 key");
         if (!keyProofHolds(bytesOf(*publicKey), "enroll", req.host, body.challenge,
                            box ? std::string_view{*box} : std::string_view{},
                            bytesOf(*signature)))
            return bad("The secret key's proof was not accepted: it is not this key's, for this "
                       "set-up");

         auto enrol = enrolment();
         if (enrol.state != Arming::armed)
            return bad("Enrolment is not armed");

         auto            now        = nowUs();
         auto            cookie     = randomBase64Url();
         auto            identifier = hashOf(*publicKey);
         AdminPasskeyRow admin{
             .credentialId = std::vector<char>(identifier.begin(), identifier.end()),
             .publicKey    = std::vector<char>(publicKey->begin(), publicKey->end()),
             .created      = now,
             .kind         = AdminPasskeyRow::key};
         bool            stored   = false;
         ChainTokens     retired;
         auto            service  = XAdmin{};
         auto            admins   = service.open<AdminPasskeyTable>();
         auto            spent    = service.open<AdminEnrollSpentTable>();
         auto            sessions = service.open<AdminSessionTable>();
         PSIBASE_SUBJECTIVE_TX
         {
            // Two set-ups at once: the first one stands
            retired.clear();
            stored = !admins.get({}).has_value();
            if (stored)
            {
               admins.put(admin);
               spent.put(AdminEnrollSpentRow{hexOf(enrol.passwordHash)});
               putSession(sessions, newSession(cookie, now, admin.credentialId), now, retired);
            }
         }
         retire(retired);
         if (!stored)
            return fail(HttpStatus::conflict, adminIsSetUp);
         // The vault is handed the key's unlock secret, in its box, as it
         // is handed a passkey's: on a node that has none, that makes it.
         if (box && !challenge->vaultNonce.empty())
         {
            auto request =
                touched("unlock", admin.credentialId, challenge->vaultNonce, bytesFrom(*box));
            request.name = std::string{adminName};
            auto answer  = vaultCall(request);
            return json(HttpStatus::ok,
                        PasskeySignedInReply{.vault = answer.error ? *answer.error : answer.text},
                        {sessionCookie(cookie, sessionSeconds)});
         }
         return json(HttpStatus::ok, SignedInReply{}, {sessionCookie(cookie, sessionSeconds)});
      }

      // What a secret key's sign-in is answered on a node whose admin is
      // not one, or that has no admin: nothing if the admin is a key.
      std::optional<HttpReply> notAKeyAdmin(const std::optional<AdminPasskeyRow>& admin)
      {
         if (!admin)
            return fail(HttpStatus::conflict, noAdminYet);
         if (admin->kind != AdminPasskeyRow::key)
            return fail(HttpStatus::conflict, adminIsPasskey);
         return {};
      }

      // POST /admin-login/key/begin {}: a challenge for a sign-in with the
      // admin's secret key. Anybody may ask (waitForRoom).
      HttpReply keySignInBegin(const HttpRequest& req)
      {
         if (auto refused = notAKeyAdmin(XAdmin{}.open<AdminPasskeyTable>().get({})))
            return std::move(*refused);
         return keyBegun(req, AdminChallengeRow::keySignIn, signInChallengeUs);
      }

      // POST /admin-login/key/finish {"challenge", "signature", "box"?}: a
      // sign-in with the admin's secret key. THE PROOF IS CHECKED BEFORE
      // THE VAULT IS ASKED ANYTHING: a request that does not hold the
      // admin's key signs nobody in, costs the vault none of its wrong
      // tries, and learns nothing of what the vault would have said.
      HttpReply keySignInFinish(const HttpRequest& req)
      {
         auto refuse = [](std::string_view message)
         { return fail(HttpStatus::forbidden, message); };
         auto service = XAdmin{};
         auto admin   = service.open<AdminPasskeyTable>().get({});
         if (auto refused = notAKeyAdmin(admin))
            return std::move(*refused);
         KeyFinishRequest body;
         if (req.body.size() > maxFinishBody || !parse(req.body, body))
            return refuse("Expected {\"challenge\", \"signature\"} and the box");
         auto challenge = takeChallenge(body.challenge, AdminChallengeRow::keySignIn);
         if (!challenge)
            return refuse("The challenge was not given for a sign-in with a secret key, was "
                          "used, or has expired");
         std::optional<std::string> box;
         if (body.box)
         {
            box = decode(*body.box, maxBox);
            if (!box)
               return refuse("A field is not base64url or is too long");
         }
         auto signature = decode(body.signature, keySignature);
         if (!signature)
            return refuse("A field is not base64url or is too long");
         if (!keyProofHolds(bytesOf(admin->publicKey), "sign-in", req.host, body.challenge,
                            box ? std::string_view{*box} : std::string_view{},
                            bytesOf(*signature)))
            return refuse(notTheKey);

         auto        now      = nowUs();
         auto        cookie   = randomBase64Url();
         auto        sessions = service.open<AdminSessionTable>();
         ChainTokens retired;
         PSIBASE_SUBJECTIVE_TX
         {
            retired.clear();
            putSession(sessions, newSession(cookie, now, admin->credentialId), now, retired);
         }
         retire(retired);

         // The proof is the admin's key's: its unlock secret goes to the
         // vault, in the box, with the nonce that was kept for this
         // sign-in. Whatever the vault says, the admin is signed in.
         PasskeySignedInReply reply;
         if (challenge->vaultNonce.empty())
            reply.vault = "the node's vault gave no challenge for this sign-in";
         else if (!box)
            reply.vault = "no-prf";
         else
         {
            auto request =
                touched("unlock", admin->credentialId, challenge->vaultNonce, bytesFrom(*box));
            request.name = std::string{adminName};
            auto answer  = vaultCall(request);
            reply.vault  = answer.error ? *answer.error : answer.text;
         }
         return json(HttpStatus::ok, reply, {sessionCookie(cookie, sessionSeconds)});
      }

      struct TokenReply
      {
         std::string token;
         // Seconds since 1970
         std::uint32_t expires = 0;
         PSIO_REFLECT(TokenReply, token, expires)
      };

      HttpReply issueToken(const HttpRequest& req, const std::function<bool()>& authorized)
      {
         // As for any admin route: the reply says nothing about why
         if (!authorized())
            return fail(HttpStatus::unauthorized, "Not authorized");
         auto          session = liveSession(req);
         auto          now     = nowUs();
         auto          token   = randomBase64Url();
         AdminTokenRow row{.id      = hexOf(hashOf(token)),
                           .session = session ? session->id : std::string{},
                           .expires = now + static_cast<std::int64_t>(tokenSeconds) * second,
                           .created = now};
         auto          service  = XAdmin{};
         auto          tokens   = service.open<AdminTokenTable>();
         auto          sessions = service.open<AdminSessionTable>();
         PSIBASE_SUBJECTIVE_TX
         {
            std::vector<AdminTokenRow> rows;
            for (auto existing : tokens.getIndex<0>())
               rows.push_back(std::move(existing));
            std::ranges::sort(rows, {}, &AdminTokenRow::created);
            std::size_t mine = 0;
            for (const auto& existing : rows)
               if (existing.expires > now && existing.session == row.session)
                  ++mine;
            for (const auto& existing : rows)
            {
               bool dead = existing.expires <= now;
               if (!dead && !existing.session.empty())
               {
                  auto owner = sessions.get(existing.session);
                  dead       = !owner || owner->expires <= now;
               }
               if (dead)
                  tokens.remove(existing);
               else if (existing.session == row.session && mine >= maxTokens)
               {
                  tokens.remove(existing);
                  --mine;
               }
            }
            tokens.put(row);
         }
         return json(HttpStatus::ok,
                     TokenReply{token,
                                static_cast<std::uint32_t>(row.expires / second)});
      }

      HttpReply signOut(const HttpRequest& req)
      {
         if (auto cookie = cookieValue(req, cookieName); cookie && cookie->size() == 43)
         {
            auto        sessions = XAdmin{}.open<AdminSessionTable>();
            auto        id       = sessionId(*cookie);
            ChainTokens retired;
            PSIBASE_SUBJECTIVE_TX
            {
               retired.clear();
               if (auto row = sessions.get(id))
                  sessions.remove(*row);
               forgetTokens(id, retired);
            }
            retire(retired);
         }
         return HttpReply{.status  = HttpStatus::noContent,
                          .headers = {sessionCookie("", 0), {"Cache-Control", "no-store"}}};
      }

      // ------------------------------------------------ the vault's routes

      // The id of the passkey whose session the request carries and may
      // act on (`authorizes`: anything but a plain read comes from the
      // admin host's own pages). A chain account's session, the node's
      // socket and a token for the other services are none.
      std::optional<std::vector<char>> passkeyOf(const HttpRequest& req)
      {
         if (!authorizes(req))
            return {};
         auto session = liveSession(req);
         if (!session || session->credential.empty())
            return {};
         return std::move(session->credential);
      }

      // What the vault says of itself (VAULT.md section 7, `state`), or
      // nothing and why
      std::optional<psio::json_value> vaultState(std::string& error)
      {
         auto reply = vaultCall({.method = "state"});
         if (reply.error)
         {
            error = *reply.error;
            return {};
         }
         psio::json_value value;
         if (!psio::decode_json_checked(psio::ijson{},
                                        std::span<const char>{reply.text.data(), reply.text.size()},
                                        value)
                  .ok() ||
             !value.as_object())
         {
            error = "the node's vault gave an answer x-admin does not understand";
            return {};
         }
         return value;
      }

      // How a passkey stands with the vault: "sealed" (it unlocks it),
      // "waiting", or "unknown"
      std::string_view standing(const psio::json_value& state, std::string_view credentialHex)
      {
         const auto* admins = state.find("admins");
         const auto* list   = admins ? admins->as_array() : nullptr;
         if (list)
            for (const auto& admin : *list)
            {
               const auto* id     = admin.find("credential");
               const auto* sealed = admin.find("sealed");
               if (id && id->as_string() && *id->as_string() == credentialHex)
                  return sealed && sealed->as_bool() && *sealed->as_bool() ? "sealed" : "waiting";
            }
         return "unknown";
      }

      // THE ONE READ of whether the node's vault was unlocked by the
      // node's test option, --insecure-test-mode, instead of a passkey
      // (VAULT.md, section 9): the vault's own word, `development` in its state. A vault that
      // does not say so is not.
      bool inDevelopment(const psio::json_value& state)
      {
         const auto* said = state.find("development");
         return said && said->as_bool() && *said->as_bool();
      }

      // "secret key" on a node whose admin is one, "passkey" on any other:
      // for a sentence that names what the admin signs in with
      bool keyNode()
      {
         auto admin = XAdmin{}.open<AdminPasskeyTable>().get({});
         return admin && admin->kind == AdminPasskeyRow::key;
      }

      // GET /vault: the vault's own state, and what x-admin adds for the
      // page: how THIS session's passkey stands, whether a sign-in with it
      // unlocks (or makes) the vault, and why not.
      //
      // The vault lists its admins by their ids. Of an admin who is a
      // secret key the id is made from the key (the hash of its public
      // key), so it is said only to a session that key made: for anybody
      // else who may read the state (a chain account appointed as admin, a
      // test node's socket) the id of that entry is left empty.
      HttpReply vaultView(const HttpRequest& req)
      {
         std::string error;
         auto        state = vaultState(error);
         if (!state)
            return fail(HttpStatus::serviceUnavailable, error);
         const bool byKey = keyNode();
         if (byKey)
         {
            auto admin  = XAdmin{}.open<AdminPasskeyTable>().get({});
            auto keyId  = hexOf(std::span<const char>{admin->credentialId});
            auto mine   = passkeyOf(req);
            bool itsOwn = mine && hexOf(std::span<const char>{*mine}) == keyId;
            auto* admins = state->find("admins");
            auto* list   = admins ? admins->as_array() : nullptr;
            if (!itsOwn && list)
               for (auto& entry : *list)
               {
                  auto* id = entry.find("credential");
                  if (id && id->as_string() && *id->as_string() == keyId)
                     entry.set("credential", std::string{});
               }
         }
         // Whether the vault was unlocked from the node's development
         // secret instead of a passkey: the vault's own word, passed on;
         // a vault that does not say is not.
         state->set("development", inDevelopment(*state));
         const auto* word       = state->find("state");
         bool        none       = word && word->as_string() && *word->as_string() == "none";
         auto        credential = passkeyOf(req);
         bool        canUnlock  = false;
         std::string why;
         if (!credential)
         {
            state->set("thisCredential", nullptr);
            why = byKey ? "This session is not the admin's secret key's. Only the admin's secret "
                          "key unlocks the node's vault."
                        : "This session is not an admin passkey's. Only an admin passkey unlocks "
                          "the node's vault.";
         }
         else
         {
            auto id    = hexOf(std::span<const char>{*credential});
            auto stand = standing(*state, id);
            psio::json_value mine;
            mine.set("id", id);
            mine.set("status", stand);
            state->set("thisCredential", std::move(mine));
            if (stand == "sealed" || (stand == "unknown" && none))
               canUnlock = true;
            else if (stand == "waiting")
               why = byKey ? "This secret key is waiting: an admin who unlocks the node's vault "
                             "has to approve it."
                           : "This passkey is waiting: an admin whose passkey unlocks the node's "
                             "vault has to approve it.";
            else
               why = byKey ? "The node's vault does not know this secret key yet. Sign in with "
                             "it again."
                           : "The node's vault does not know this passkey yet. Sign in with it "
                             "again.";
         }
         state->set("canUnlock", canUnlock);
         state->set("why", canUnlock ? psio::json_value{} : psio::json_value{why});
         return json(HttpStatus::ok, *state);
      }

      struct TouchChallenge
      {
         std::string publicKey;
         std::string nonce;
         std::string rpId;
         // The passkey to touch: this session's
         std::string credentialId;
         PSIO_REFLECT(TouchChallenge, publicKey, nonce, rpId, credentialId)
      };

      // The answer of POST /vault/sign-as-accounts: r and s of each, base64url
      struct SignaturesReply
      {
         std::vector<std::string> signatures;
         PSIO_REFLECT(SignaturesReply, signatures)
      };

      // The answer of POST /vault/account-key: the DER SubjectPublicKeyInfo,
      // base64url
      struct AccountKeyReply
      {
         std::string label;
         std::string publicKey;
         PSIO_REFLECT(AccountKeyReply, label, publicKey)
      };

      bool isHex(std::string_view text)
      {
         return std::ranges::all_of(text, [](char c) {
            return (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f');
         });
      }

      // POST /vault/approve and /vault/remove-admin: the body names the
      // OTHER passkey and carries the touch, {"credential": hex, "touch":
      // {"nonce", "box"}}, and nothing else. Who is acting is the
      // session's passkey, and the vault is handed that one.
      HttpReply vaultAdmins(const HttpRequest&       req,
                            std::string_view         method,
                            const std::vector<char>& acting)
      {
         constexpr std::string_view shape =
             "Expected {\"credential\", \"touch\": {\"nonce\", \"box\"}} and nothing else: who "
             "is acting is the passkey of the session";
         auto bad = [&] { return fail(HttpStatus::badRequest, shape); };
         psio::json_value body;
         if (req.body.size() > maxVaultBody || !parse(req.body, body))
            return bad();
         const auto* members = body.as_object();
         const auto* other   = body.find("credential");
         const auto* touch   = body.find("touch");
         if (!members || members->size() != 2 || !other || !other->as_string() || !touch ||
             !touch->as_object() || touch->as_object()->size() != 2)
            return bad();
         const auto* nonceText = touch->find("nonce");
         const auto* boxText   = touch->find("box");
         if (!nonceText || !nonceText->as_string() || !boxText || !boxText->as_string())
            return bad();
         const auto& target = *other->as_string();
         if (target.empty() || target.size() % 2 || target.size() > 2 * maxCredentialId ||
             !isHex(target))
            return fail(HttpStatus::badRequest,
                        "credential is a passkey's id in lower-case hex, as the vault lists it");
         auto nonce = decode(*nonceText->as_string(), vaultNonce);
         auto box   = decode(*boxText->as_string(), maxBox);
         if (!nonce || nonce->size() != vaultNonce || !box)
            return fail(HttpStatus::badRequest, "The touch is not base64url or is too long");

         // x-admin's own wall, before the vault's: only a passkey that
         // unlocks the vault administers it.
         std::string error;
         auto        state = vaultState(error);
         if (!state)
            return fail(HttpStatus::serviceUnavailable, error);
         if (standing(*state, hexOf(std::span<const char>{acting})) != "sealed")
            return fail(HttpStatus::forbidden,
                        std::string{"This session's "} + (keyNode() ? "secret key" : "passkey") +
                            " does not unlock the node's vault, so it cannot change who does");
         auto request = touched(method, acting, bytesFrom(*nonce), bytesFrom(*box));
         request.text = target;
         auto reply   = vaultCall(request);
         // The vault's own words
         if (reply.error)
            return fail(HttpStatus::forbidden, *reply.error);
         return vaultView(req);
      }

      // POST /vault/set-secret, /vault/remove-secret, /vault/prepare and
      // /vault/activate: what an admin does to ONE name in the vault
      // (VAULT.md, sections 6 and 7). The body is {"label", "touch":
      // {"nonce", "box"}} and, for set-secret, "value": the secret as it
      // was typed. Nothing else. The value goes to the vault and nowhere
      // else: it is not kept, not logged and not in any reply (the view
      // that is answered lists the labels of the secrets, never a value).
      //
      // `acting` is the session's passkey. On a test node
      // (--insecure-test-mode) there is none and the vault asks for no
      // touch: there the body has no "touch" and the request is the
      // socket's.
      HttpReply vaultLabelled(const HttpRequest&                      req,
                              std::string_view                        method,
                              const std::optional<std::vector<char>>& acting)
      {
         // sign-as-accounts: "label" is one or more names
         // `node.account.<name>`, separated by commas, and "value" is the
         // 32-byte digest of a transaction, base64url. The answer is the
         // digest's signature by each key, in that order: what the chain
         // takes as the proofs of a transaction that claims those keys.
         // The keys sign for chain accounts and nothing else (VAULT.md,
         // section 4); the vault asks for a touch each time.
         const bool signs      = method == "sign-as-accounts";
         const bool takesValue = method == "set-secret" || signs;
         const auto shape      = std::string{"Expected {\"label\""} +
                                 (takesValue ? ", \"value\"" : "") +
                                 (acting ? ", \"touch\": {\"nonce\", \"box\"}" : "") +
                                 "} and nothing else";
         auto             bad = [&] { return fail(HttpStatus::badRequest, shape); };
         psio::json_value body;
         if (req.body.size() > maxVaultBody || !parse(req.body, body))
            return bad();
         const auto* members = body.as_object();
         const auto* label   = body.find("label");
         const auto* value   = body.find("value");
         const auto* touch   = body.find("touch");
         if (!members || members->size() != 1u + (takesValue ? 1 : 0) + (acting ? 1 : 0) ||
             !label || !label->as_string() || (takesValue != (value != nullptr)) ||
             (value && !value->as_string()) || (acting.has_value() != (touch != nullptr)))
            return bad();
         const auto& name = *label->as_string();
         if (name.empty() || name.size() > (signs ? 4 * maxVaultLabel : maxVaultLabel))
            return fail(HttpStatus::badRequest,
                        "label is the name in the vault, <owner>.<name>, such as x-signup.github");
         std::optional<std::string> digest;
         if (signs)
         {
            digest = decode(*value->as_string(), 32);
            if (!digest || digest->size() != 32)
               return fail(HttpStatus::badRequest,
                           "value is the transaction's digest: 32 bytes, base64url");
         }
         if (value && !signs &&
             (value->as_string()->empty() || value->as_string()->size() > maxVaultSecret))
            return fail(HttpStatus::badRequest,
                        "value is the secret, 1 to 1024 bytes (to take one away, remove it)");

         NodeVault::Request request{.method = std::string{method}};
         if (acting)
         {
            if (!touch->as_object() || touch->as_object()->size() != 2)
               return bad();
            const auto* nonceText = touch->find("nonce");
            const auto* boxText   = touch->find("box");
            if (!nonceText || !nonceText->as_string() || !boxText || !boxText->as_string())
               return bad();
            auto nonce = decode(*nonceText->as_string(), vaultNonce);
            auto box   = decode(*boxText->as_string(), maxBox);
            if (!nonce || nonce->size() != vaultNonce || !box)
               return fail(HttpStatus::badRequest, "The touch is not base64url or is too long");
            // x-admin's own wall, before the vault's
            std::string error;
            auto        state = vaultState(error);
            if (!state)
               return fail(HttpStatus::serviceUnavailable, error);
            if (standing(*state, hexOf(std::span<const char>{*acting})) != "sealed")
               return fail(HttpStatus::forbidden,
                           std::string{"This session's "} + (keyNode() ? "secret key" : "passkey") +
                               " does not unlock the node's vault, so it cannot change what is in "
                               "it");
            request = touched(method, *acting, bytesFrom(*nonce), bytesFrom(*box));
         }
         request.name = name;
         if (digest)
            request.bytes.assign(digest->begin(), digest->end());
         else if (value)
            request.bytes.assign(value->as_string()->begin(), value->as_string()->end());
         auto reply = vaultCall(request);
         // The vault's own words
         if (reply.error)
            return fail(HttpStatus::forbidden, *reply.error);
         if (signs)
         {
            if (reply.bytes.empty() || reply.bytes.size() % 64)
               return fail(HttpStatus::serviceUnavailable,
                           "the node's vault gave no signatures");
            SignaturesReply signatures;
            for (std::size_t at = 0; at < reply.bytes.size(); at += 64)
               signatures.signatures.push_back(
                   toBase64Url(std::string_view{reply.bytes.data() + at, 64}));
            return json(HttpStatus::ok, signatures);
         }
         return vaultView(req);
      }
   }  // namespace

   std::optional<std::pair<LogMessage::Severity, std::string>> onStart(bool reset)
   {
      auto        service = XAdmin{};
      ChainTokens retired;
      PSIBASE_SUBJECTIVE_TX
      {
         retired.clear();
         // A start is a start: the tries are counted and the challenges
         // are good within one run of the node.
         auto tries = service.open<AdminEnrollTriesTable>();
         if (auto row = tries.get({}))
            tries.remove(*row);
         auto devTries = service.open<AdminDevTriesTable>();
         if (auto row = devTries.get({}))
            devTries.remove(*row);
         auto                           challenges = service.open<AdminChallengeTable>();
         std::vector<AdminChallengeRow> issued;
         for (auto row : challenges.getIndex<0>())
            issued.push_back(std::move(row));
         for (const auto& row : issued)
            challenges.remove(row);
         // A development login must never carry into a different run or node mode.
         auto                         sessions = service.open<AdminSessionTable>();
         std::vector<AdminSessionRow> signedIn;
         for (auto row : sessions.getIndex<0>())
            if (reset || row.credential.empty())
               signedIn.push_back(std::move(row));
         for (const auto& row : signedIn)
         {
            sessions.remove(row);
            if (!reset)
               forgetTokens(row.id, retired);
         }
         if (reset)
         {
            auto passkeys = service.open<AdminPasskeyTable>();
            if (auto row = passkeys.get({}))
               passkeys.remove(*row);
            auto spent = service.open<AdminEnrollSpentTable>();
            if (auto row = spent.get({}))
               spent.remove(*row);
            // Every token, also those of callers that had no session
            auto                       tokens = service.open<AdminTokenTable>();
            std::vector<AdminTokenRow> issuedTokens;
            for (auto row : tokens.getIndex<0>())
               issuedTokens.push_back(std::move(row));
            for (const auto& row : issuedTokens)
               tokens.remove(row);
            auto chain = service.open<AdminChainTokenTable>();
            for (auto row : chain.getIndex<0>())
               retired.push_back(std::move(row));
            for (const auto& row : retired)
               chain.remove(row);
         }
      }
      retire(retired);

      using Severity = LogMessage::Severity;
      std::string message;
      if (reset)
         message = "The admin passkey and every admin session were forgotten (" +
                   std::string{resetOption} + "). ";
      auto        severity = Severity::notice;
      if (devPasswordHash())
         return std::pair{severity, message + "Development password login enabled for this test node."};
      std::string variable{passwordVariable};
      switch (enrolment().state)
      {
         case Arming::armed:
            message += "Admin passkey enrolment is armed: the one-time password in " + variable +
                       " enrols a passkey on the admin page.";
            break;
         case Arming::unset:
            if (!reset)
               severity = Severity::info;
            message += "Admin passkey enrolment is not armed: " + variable + " is not set.";
            break;
         case Arming::tooShort:
            message += "Admin passkey enrolment is not armed: " + variable +
                       " is shorter than 16 characters.";
            break;
         case Arming::tooLong:
            message += "Admin passkey enrolment is not armed: " + variable +
                       " is longer than 256 characters.";
            break;
         case Arming::spent:
            message += "Admin passkey enrolment is not armed: the password in " + variable +
                       " was used already.";
            break;
         case Arming::enrolled:
            // Nothing to say unless a password was given and does nothing
            if (!getEnv(passwordVariable))
               return {};
            message += "An admin passkey is enrolled: " + variable +
                       " is ignored. Start the node once with " + std::string{resetOption} +
                       " to enrol another.";
            break;
         case Arming::triesUsed:
            break;
      }
      if (message.empty())
         return {};
      return std::pair{severity, std::move(message)};
   }

   std::optional<std::string> resetRefusal()
   {
      auto reply = vaultCall({.method = "state"});
      // A node that has no vault at all has nothing to lose
      if (reply.error && *reply.error == vaultNoVault)
         return {};
      if (!reply.error)
      {
         psio::json_value state;
         if (psio::decode_json_checked(psio::ijson{},
                                       std::span<const char>{reply.text.data(), reply.text.size()},
                                       state)
                 .ok())
         {
            const auto* word = state.find("state");
            if (word && word->as_string() && *word->as_string() == "none")
               return {};
            // A test node's vault was unlocked by the node's test option,
            // not by a passkey: forgetting the passkey loses nothing in it
            if (inDevelopment(state))
               return {};
         }
      }
      // Made (locked or unlocked), or a vault that cannot say
      return std::string{"--admin-reset-passkey would leave the node's vault with no passkey that "
                         "opens it: its keys and secrets would be lost. Sign in with a passkey "
                         "that unlocks the vault and add the new one from there."};
   }

   std::optional<std::string> startRefusal(bool reset, const std::string& adminUrl)
   {
      // A TEST NODE STARTS WITHOUT A WAY TO GET A PASSKEY. The node was
      // started with --insecure-test-mode, and its vault says so
      // (`development`). That is safe to let start because THE NODE refuses
      // that option, before it gets here, on any listener beyond this
      // machine (anything but a UNIX socket, 127.0.0.0/8 or ::1) and on any
      // host name that others resolve (rust/node/psinode run.rs,
      // `attach_vault`): such a node is a developer's own, on loopback.
      // The option enrols nothing and makes nobody an admin by itself: no
      // passkey is recorded, enrolment is not armed, and who is an admin
      // is decided for each request as on any node. All this does is not
      // stop the start.
      {
         std::string error;
         if (auto state = vaultState(error); state && inDevelopment(*state))
            return {};
      }
      std::string variable{passwordVariable};
      std::string option{resetOption};
      std::string why;
      switch (enrolment().state)
      {
         case Arming::armed:
         case Arming::enrolled:
         // Tries are counted from the start, so not at a start
         case Arming::triesUsed:
            return {};
         case Arming::unset:
            why = variable + " is not set";
            break;
         case Arming::tooShort:
            why = variable + " is too short: it is shorter than 16 characters";
            break;
         case Arming::tooLong:
            why = variable + " is too long: it is longer than 256 characters";
            break;
         case Arming::spent:
            why = "the password in " + variable + " was already used";
            break;
      }
      std::string message = "This node has no admin passkey and cannot enrol one: " + why + ".\n";
      if (reset)
         message += "(" + option + " forgot the passkey that was enrolled. A reset needs a new " +
                    "one-time password with it.)\n";
      message +=
          "A node is administered with a passkey, so it does not start without a way to get "
          "one. To set it up:\n"
          "  1. Set " + variable + " to a one-time password of at least 16 characters.\n"
          "  2. Start the node.\n"
          "  3. Open " + adminUrl + " and enter the password to enrol a passkey. "
          "The password is spent by that.\n"
          "After that the node starts without the variable: the passkey is kept. To replace "
          "it, start the node once with " + option + " and a new one-time password.\n"
          "A test node (--insecure-test-mode, on this machine only) needs neither: its UNIX "
          "socket is its administrator. On no other node is a connection an admin's by where "
          "it comes from.";
      return message;
   }

   bool development()
   {
      std::string error;
      auto        state = vaultState(error);
      return state && inDevelopment(*state);
   }

   bool authorizes(const HttpRequest& req)
   {
      // The cookie belongs to the admin host: it means nothing elsewhere
      if (!adminRootHost(req.host) || !hasSession(req))
         return false;
      // ... and only on a request of the admin page's own, whatever its
      // method (fromAdminPage).
      return fromAdminPage(req);
   }

   bool cookieMayAct(const HttpRequest& req)
   {
      // On the admin host: the rule of the admin's own cookie.
      if (adminRootHost(req.host))
         return fromAdminPage(req);
      // On another host of the node the admin page is another origin, and
      // a browser names it in what the page asks there (a request across
      // origins carries its Origin): that origin, or the host's own.
      // Without an Origin only a page of the host itself counts. A request
      // another host's page caused without naming itself, and a caller
      // that says nothing of where it is from, do not.
      if (auto origin = req.getHeader("origin"))
         return isOwnOrigin(req, *origin) || isAdminOriginFor(req, *origin);
      auto site = req.getHeader("sec-fetch-site");
      return site && iequal(*site, "same-origin");
   }

   bool tokenAuthorizes(const HttpRequest& req)
   {
      // The Origin first: on the admin host, or from any page but the
      // admin host's own, a token is not looked at.
      auto origin = req.getHeader("origin");
      if (!origin || !isAdminOriginFor(req, *origin))
         return false;
      auto token = presentedToken(req);
      return token && tokenIsLive(*token);
   }

   std::optional<Session> sessionOf(const HttpRequest& req)
   {
      auto session = liveSession(req);
      if (!session)
         return {};
      auto left = (session->expires - nowUs()) / second;
      return Session{session->id,
                     static_cast<std::uint32_t>(
                         std::clamp<std::int64_t>(left, 1, tokenSeconds))};
   }

   void rememberChainToken(const std::string& session, const std::string& id, std::int64_t exp)
   {
      AdminChainTokenRow row{.id = id, .session = session, .exp = exp};
      auto               chain = XAdmin{}.open<AdminChainTokenTable>();
      auto               now   = nowUs() / second;
      ChainTokens        retired;
      PSIBASE_SUBJECTIVE_TX
      {
         retired.clear();
         ChainTokens rows;
         for (auto existing : chain.getIndex<0>())
            rows.push_back(std::move(existing));
         // The oldest first: all last as long, but for a session's end
         std::ranges::sort(rows, {}, &AdminChainTokenRow::exp);
         std::size_t mine = 0;
         for (const auto& existing : rows)
            if (existing.exp >= now && existing.session == session)
               ++mine;
         for (const auto& existing : rows)
         {
            if (existing.exp < now)
               chain.remove(existing);
            else if (existing.session == session && mine >= maxTokens)
            {
               chain.remove(existing);
               retired.push_back(existing);
               --mine;
            }
         }
         chain.put(row);
      }
      retire(retired);
   }

   std::optional<HttpReply> serve(const HttpRequest& req, const std::function<bool()>& authorized)
   {
      auto rootHost = adminRootHost(req.host);
      if (!rootHost)
         return {};
      auto path = req.path();
      if (path == "/admin-login/state")
      {
         if (req.method != "GET")
            return HttpReply::methodNotAllowed(req);
         return state(req, *rootHost, authorized);
      }
      bool known = path == "/admin-login/enroll/begin" || path == "/admin-login/enroll/finish" ||
                   path == "/admin-login/begin" || path == "/admin-login/finish" ||
                   path == "/admin-login/out" || path == "/admin-login/token" ||
                   path == "/admin-login/key/enroll/begin" ||
                   path == "/admin-login/key/enroll/finish" ||
                   path == "/admin-login/key/begin" || path == "/admin-login/key/finish" ||
                   path == "/admin-login/dev-password";
      if (!known)
         return fail(HttpStatus::notFound, "No such route");
      if (req.method != "POST")
         return HttpReply::methodNotAllowed(req);
      if (!fromOwnOrigin(req))
         return fail(HttpStatus::forbidden, "Only the admin host's own pages");
      if (path == "/admin-login/dev-password")
         return devSignIn(req);
      if (path == "/admin-login/enroll/begin")
         return enrollBegin(req, *rootHost);
      if (path == "/admin-login/enroll/finish")
         return enrollFinish(req);
      if (path == "/admin-login/begin")
         return signInBegin(req);
      if (path == "/admin-login/finish")
         return signInFinish(req);
      if (path == "/admin-login/key/enroll/begin")
         return keyEnrollBegin(req);
      if (path == "/admin-login/key/enroll/finish")
         return keyEnrollFinish(req);
      if (path == "/admin-login/key/begin")
         return keySignInBegin(req);
      if (path == "/admin-login/key/finish")
         return keySignInFinish(req);
      if (path == "/admin-login/token")
         return issueToken(req, authorized);
      return signOut(req);
   }
   std::optional<VaultActor> vaultActor(const HttpRequest& req)
   {
      if (authorizes(req))
      {
         auto session = liveSession(req);
         if (session && !session->credential.empty())
            return VaultActor{std::move(session->id), std::move(session->credential)};
      }
      if (development())
         return VaultActor{};
      return {};
   }

   std::optional<HttpReply> grantSignature(const VaultActor&       actor,
                                           const psio::json_value* touch,
                                           std::string_view        labels,
                                           std::string_view        purpose,
                                           std::span<const char>   binding)
   {
      NodeVault::Request request{.method = "grant-signature"};
      if (actor.credential.has_value() != (touch != nullptr))
         return fail(HttpStatus::badRequest,
                     actor.credential ? "The passkey's touch is missing"
                                      : "This node asks for no touch");
      if (actor.credential)
      {
         if (!touch->as_object() || touch->as_object()->size() != 2)
            return fail(HttpStatus::badRequest, "A touch is {\"nonce\", \"box\"}");
         const auto* nonceText = touch->find("nonce");
         const auto* boxText   = touch->find("box");
         if (!nonceText || !nonceText->as_string() || !boxText || !boxText->as_string())
            return fail(HttpStatus::badRequest, "A touch is {\"nonce\", \"box\"}");
         auto nonce = decode(*nonceText->as_string(), vaultNonce);
         auto box   = decode(*boxText->as_string(), maxBox);
         if (!nonce || nonce->size() != vaultNonce || !box)
            return fail(HttpStatus::badRequest, "The touch is not base64url or is too long");
         // x-admin's own wall, before the vault's
         std::string error;
         auto        state = vaultState(error);
         if (!state)
            return fail(HttpStatus::serviceUnavailable, error);
         if (standing(*state, hexOf(std::span<const char>{*actor.credential})) != "sealed")
            return fail(HttpStatus::forbidden,
                        std::string{"This session's "} + (keyNode() ? "secret key" : "passkey") +
                            " does not unlock the node's vault, so it cannot have it sign");
         request = touched("grant-signature", *actor.credential, bytesFrom(*nonce), bytesFrom(*box));
      }
      request.name = std::string{labels};
      request.text = std::string{purpose};
      request.bytes.assign(binding.begin(), binding.end());
      auto reply = vaultCall(request);
      // The vault's own words
      if (reply.error)
         return fail(HttpStatus::forbidden, *reply.error);
      return {};
   }

   HttpReply refusal(HttpStatus status, std::string_view message)
   {
      return fail(status, message);
   }

   std::optional<HttpReply> serveVault(const HttpRequest& req, const std::function<bool()>& authorized)
   {
      auto path     = req.path();
      static constexpr std::string_view labelled[] = {"set-secret", "remove-secret", "prepare",
                                                      "activate", "sign-as-accounts"};
      std::string_view labelledMethod;
      for (auto method : labelled)
         if (path.size() == 7 + method.size() && path.starts_with("/vault/") &&
             path.substr(7) == method)
            labelledMethod = method;
      bool isAction = path == "/vault/lock" || path == "/vault/challenge" ||
                      path == "/vault/approve" || path == "/vault/remove-admin" ||
                      path == "/vault/account-key" || !labelledMethod.empty();
      if (path != "/vault" && !isAction)
         return fail(HttpStatus::notFound, "No such route");
      if (req.method != (isAction ? "POST" : "GET"))
         return HttpReply::methodNotAllowed(req);
      // Not an admin at all: x-admin answers with its check's refusal
      if (!authorized())
         return {};
      if (!isAction)
         return vaultView(req);

      // A chain account appointed as admin administers the node and never
      // the vault (VAULT.md section 3): everything but reading its state is
      // for a session that a passkey made, from the admin host's own pages.
      auto credential = passkeyOf(req);
      // A test node (--insecure-test-mode) has no passkey and its vault
      // asks for no touch (VAULT.md, section 9): there, what is done to a
      // name in the vault is done for whoever is the node's admin, which
      // is its socket.
      if (!credential && !labelledMethod.empty() && development())
         return vaultLabelled(req, labelledMethod, {});
      // POST /vault/account-key {"label": "node.account.<name>"}: the public
      // key of a key of the vault's that signs for a chain account (the
      // producer's account at boot: VAULT.md, section 4). No touch: a public
      // key, made at the first ask. For the passkey's session, and on a
      // test node for its admin.
      if (path == "/vault/account-key" && (credential || development()))
      {
         psio::json_value body;
         const auto*      label = parse(req.body, body) ? body.find("label") : nullptr;
         if (req.body.size() > maxVaultBody || !label || !label->as_string() ||
             !body.as_object() || body.as_object()->size() != 1 ||
             label->as_string()->size() > maxVaultLabel)
            return fail(HttpStatus::badRequest, "Expected {\"label\": \"node.account.<name>\"}");
         auto reply = vaultCall({.method = "account-key", .name = *label->as_string()});
         if (reply.error)
            return fail(HttpStatus::forbidden, *reply.error);
         return json(HttpStatus::ok,
                     AccountKeyReply{.label     = *label->as_string(),
                                     .publicKey = toBase64Url(std::string_view{
                                         reply.bytes.data(), reply.bytes.size()})});
      }
      if (!credential)
         return fail(HttpStatus::forbidden,
                     keyNode() ? "Only a session of the admin's secret key, from the admin page, "
                                 "administers the node's vault"
                               : "Only a session of an admin passkey, from the admin page, "
                                 "administers the node's vault");
      if (!labelledMethod.empty())
         return vaultLabelled(req, labelledMethod, credential);
      if (path == "/vault/lock")
      {
         auto reply = vaultCall({.method = "lock"});
         if (reply.error)
            return fail(HttpStatus::serviceUnavailable, *reply.error);
         return vaultView(req);
      }
      if (path == "/vault/challenge")
      {
         // For a touch: the page asks the passkey for its secret again and
         // seals it to this key. The vault keeps the challenge: once, five
         // minutes.
         auto challenge = vaultChallenge(true);
         if (!challenge)
            return fail(HttpStatus::serviceUnavailable, "the node's vault gave no challenge");
         auto shown = challenge->json();
         return json(HttpStatus::ok,
                     TouchChallenge{.publicKey    = std::move(shown.publicKey),
                                    .nonce        = std::move(shown.nonce),
                                    .rpId         = req.host,
                                    .credentialId = toBase64Url(std::string_view{
                                        credential->data(), credential->size()})});
      }
      return vaultAdmins(req, path == "/vault/approve" ? "approve" : "remove-admin", *credential);
   }
}  // namespace LocalService::AdminLogin
