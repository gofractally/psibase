#pragma once

#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/SocketInfo.hpp>
#include <services/system/SetCode.hpp>

namespace LocalService
{
   using SystemService::CodeRefCountRow;
   using SystemService::CodeRefCountTable;

   struct AdminAccountRow
   {
      psibase::AccountNumber account;
      PSIO_REFLECT(AdminAccountRow, account);
   };
   using AdminAccountTable = psibase::Table<AdminAccountRow, &AdminAccountRow::account>;
   PSIO_REFLECT_TYPENAME(AdminAccountTable)

   struct AdminOptionsRow
   {
      bool                     p2p = false;
      std::vector<std::string> hosts;
      std::vector<std::string> peers;
      PSIO_REFLECT(AdminOptionsRow, p2p, attr(hosts, element(utf8)), attr(peers, element(utf8)))
   };
   using AdminOptionsTable = psibase::Table<AdminOptionsRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(AdminOptionsTable)

   // ---- The direct admin: one passkey, enrolled with a one-time password
   // (gofractally/psibase#2395), or a secret key in a passkey's place
   // (gofractally/psibase#3019). Times are microseconds since 1970.

   /// The node's admin. At most one. `kind` says which it is:
   ///
   /// Nothing: an enrolled passkey. `credentialId` is the credential's
   /// id, as the browser gave it; `publicKey` the passkey's. (A passkey's
   /// row has no `kind` at all, so it is byte for byte the row it was
   /// before there was any other kind.)
   ///
   /// `key`: a secret key, 32 bytes that never leave the admin's page.
   /// `publicKey` is the public half of the P-256 sign-in key the page
   /// makes from them, and `credentialId` is the SHA-256 of `publicKey`:
   /// the admin's identifier, which stands wherever a passkey's id does
   /// (a session's `credential`, the vault's). Both are made from the key,
   /// so neither is told to a caller who is not signed in with it.
   struct AdminPasskeyRow
   {
      static constexpr std::uint8_t key = 1;
      std::vector<char>             credentialId;
      /// DER SubjectPublicKeyInfo of a P-256 key, uncompressed point
      std::vector<char> publicKey;
      std::int64_t      created = 0;
      std::optional<std::uint8_t> kind;
      PSIO_REFLECT(AdminPasskeyRow, credentialId, publicKey, created, kind)
   };
   using AdminPasskeyTable = psibase::Table<AdminPasskeyRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(AdminPasskeyTable)

   /// A signed-in browser. The cookie's value is not kept: `id` is the
   /// SHA-256 of it, in hex. `credential` is the id of the passkey that
   /// made the session (enrolled it or signed in with it), or the
   /// identifier of the secret key that did: who is acting on the node's
   /// vault is read from here and from nowhere else.
   /// Empty only for development password sessions, discarded at restart.
   struct AdminSessionRow
   {
      std::string       id;
      std::int64_t      expires = 0;
      std::int64_t      created = 0;
      std::vector<char> credential;
      PSIO_REFLECT(AdminSessionRow, id, expires, created, credential)
   };
   using AdminSessionTable = psibase::Table<AdminSessionRow, &AdminSessionRow::id>;
   PSIO_REFLECT_TYPENAME(AdminSessionTable)

   /// The SHA-256 (hex) of the enrolment password that was used: the same
   /// value never arms enrolment again.
   struct AdminEnrollSpentRow
   {
      std::string passwordHash;
      PSIO_REFLECT(AdminEnrollSpentRow, passwordHash)
   };
   using AdminEnrollSpentTable = psibase::Table<AdminEnrollSpentRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(AdminEnrollSpentTable)

   /// Wrong enrolment passwords since the node started
   struct AdminEnrollTriesRow
   {
      std::uint32_t wrong = 0;
      PSIO_REFLECT(AdminEnrollTriesRow, wrong)
   };
   using AdminEnrollTriesTable = psibase::Table<AdminEnrollTriesRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(AdminEnrollTriesTable)

   struct AdminDevTriesRow
   {
      std::uint32_t wrong = 0;
      PSIO_REFLECT(AdminDevTriesRow, wrong)
   };
   using AdminDevTriesTable = psibase::Table<AdminDevTriesRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(AdminDevTriesTable)

   /// What kind of node this run is, written ONCE, when its session
   /// starts, and read by `isTestNode` (which asks nothing else, so that
   /// what goes by it on every request costs one read).
   ///
   /// `listens`: it has a listener of some kind (a port or a UNIX socket),
   /// so that somebody can reach it. A chain in the tester has none.
   ///
   /// `development`: what the vault said then: unlocked as
   /// --insecure-test-mode unlocks one. The node does that before the
   /// session starts, and refuses the option on a vault a passkey made;
   /// a vault that is not made or is locked at the start is a passkey's,
   /// and no unlock later makes it a test node's. So `false` here is "not
   /// a test node" for the whole run, never "not known yet".
   struct AdminRunRow
   {
      bool listens     = false;
      bool development = false;
      PSIO_REFLECT(AdminRunRow, listens, development)
   };
   using AdminRunTable = psibase::Table<AdminRunRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(AdminRunTable)

   /// THE ONE REQUEST, IF ANY, THAT THE ADMIN PAGE HAS OUT for a person's
   /// keys for an account (the hand-over of the producer's account), and
   /// the record of what the admin consented to (src/Handover.cpp).
   ///
   /// The admin page registers `account` and `state` (a random value the
   /// page made) with the admin's touch (`POST /handover/begin`), and
   /// x-admin spends the touch there, on a grant of ONE signature by the
   /// node's key for the producer's account, bound to `state`
   /// (rust/node/psinode/VAULT.md, `grant-signature`). The page then sends
   /// its person to the network's sign-in page with the pair. The sign-in
   /// page, which a link from anywhere can reach with any pair, offers
   /// nothing until this node says the pair is one its admin page has out
   /// (`GET /handover/pending`, open to anybody: all it says is "this
   /// pair is pending" or not). The keys come back with a proof and
   /// `POST /handover/complete` (the same admin session's) checks the
   /// proof against this row, builds the hand-over itself and has it
   /// signed under the grant. `POST /handover/finish` (an admin's) ends
   /// the request it names.
   ///
   /// One row: a new request takes the place of the one before. It is the
   /// session's: a node that starts again has none. `expires`:
   /// microseconds since 1970, ten minutes after it was begun. `session`:
   /// the id of the admin session that began it (AdminSessionRow::id);
   /// empty on a test node, where the node's socket is the admin. `used`:
   /// its one signature was asked for; the row stays, so that the same
   /// admin session can begin the same request again (a fresh touch) and
   /// nobody else can.
   struct HandoverRequestRow
   {
      std::string  account;
      std::string  state;
      std::int64_t expires = 0;
      std::string  session;
      bool         used = false;
      PSIO_REFLECT(HandoverRequestRow, account, state, expires, session, used)
   };
   using HandoverRequestTable = psibase::Table<HandoverRequestRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(HandoverRequestTable)

   /// A challenge that was issued and not yet used. `challenge` is 32 random
   /// bytes in base64url. `vaultNonce`, of a sign-in challenge: the nonce of
   /// the challenge the node's vault gave with it (32 bytes), which names
   /// the node's key the page seals the passkey's unlock secret to; empty
   /// if the vault gave none. It is used with this challenge and never
   /// taken from a request. `used`: it was presented once, which is all a
   /// challenge is good for; the record stays until it expires, because
   /// how many were issued lately is what bounds how many may be (see
   /// AdminLogin.cpp, putChallenge). `purpose`: what it was given for, and
   /// the one thing it is good for: a passkey's enrolment or sign-in, or
   /// a secret key's set-up or sign-in.
   struct AdminChallengeRow
   {
      static constexpr std::uint8_t enroll    = 0;
      static constexpr std::uint8_t signIn    = 1;
      static constexpr std::uint8_t keyEnroll = 2;
      static constexpr std::uint8_t keySignIn = 3;
      std::string                   challenge;
      std::uint8_t                  purpose = 0;
      std::int64_t                  expires = 0;
      std::int64_t                  issued  = 0;
      std::vector<char>             vaultNonce;
      bool                          used = false;
      PSIO_REFLECT(AdminChallengeRow, challenge, purpose, expires, issued, vaultNonce, used)
   };
   using AdminChallengeTable = psibase::Table<AdminChallengeRow, &AdminChallengeRow::challenge>;
   PSIO_REFLECT_TYPENAME(AdminChallengeTable)

   /// A token the admin page presents to the node's other local services
   /// (`Authorization: Bearer padm.<token>`). The token is not kept: `id`
   /// is the SHA-256 of it, in hex. `session` is the id of the admin
   /// session it was issued to, or empty if the caller had none.
   struct AdminTokenRow
   {
      std::string  id;
      std::string  session;
      std::int64_t expires = 0;
      std::int64_t created = 0;
      PSIO_REFLECT(AdminTokenRow, id, session, expires, created)
   };
   using AdminTokenTable = psibase::Table<AdminTokenRow, &AdminTokenRow::id>;
   PSIO_REFLECT_TYPENAME(AdminTokenTable)

   /// A chain login token for the account x-admin that an admin session
   /// was given (GET /admin_login), so that it can be retired with the
   /// session. `id` is the token's own id and `exp` its expiry in seconds
   /// since 1970, as r-transact gave them.
   struct AdminChainTokenRow
   {
      std::string  id;
      std::string  session;
      std::int64_t exp = 0;
      PSIO_REFLECT(AdminChainTokenRow, id, session, exp)
   };
   using AdminChainTokenTable = psibase::Table<AdminChainTokenRow, &AdminChainTokenRow::id>;
   PSIO_REFLECT_TYPENAME(AdminChainTokenTable)

   namespace Auth
   {
      struct Account
      {
         psibase::AccountNumber value;
         PSIO_REFLECT(Account, transparent(), value)
      };

      struct LocalUsername
      {
         std::string value;
         PSIO_REFLECT(LocalUsername, transparent(), value)
      };
      struct Unauthenticated
      {
         std::vector<std::string> challenges;
         PSIO_REFLECT(Unauthenticated, challenges)
      };
      using AuthResult = std::variant<Account, LocalUsername, Unauthenticated>;

      struct AuthInterface
      {
         /// This action will be called with the request, minus the body
         AuthResult checkAuth(psibase::HttpRequest request, std::optional<std::int32_t> socket);
      };
   }  // namespace Auth
   using Auth::AuthResult;

   /// Service for node administration
   struct XAdmin : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"x-admin"};
      using Subjective = psibase::SubjectiveTables<AdminAccountTable,
                                                   CodeRefCountTable,
                                                   AdminPasskeyTable,
                                                   AdminSessionTable,
                                                   AdminEnrollSpentTable,
                                                   AdminTokenTable,
                                                   AdminChainTokenTable>;
      using Session    = psibase::SessionTables<AdminOptionsTable,
                                                AdminEnrollTriesTable,
                                                AdminChallengeTable,
                                                AdminRunTable,
                                                HandoverRequestTable,
                                                AdminDevTriesTable>;
      /// Returns true if the account or the remote end of socket is a node admin
      bool isAdmin(std::optional<psibase::AccountNumber>          account,
                   std::optional<std::int32_t>                    socket,
                   std::vector<std::optional<psibase::IPAddress>> forwardedFor);

      std::optional<psibase::HttpReply> checkAuth(const psibase::HttpRequest& req,
                                                  std::optional<std::int32_t> socket);
      std::optional<psibase::HttpReply> serveSys(psibase::HttpRequest        req,
                                                 std::optional<std::int32_t> socket);

      void startSession();
      /// This action can be called inside a subjective tx
      AdminOptionsRow options();

      /// Whether this is a node for development and tests, and not one
      /// that people are served by: a test node (one started with
      /// --insecure-test-mode, whose vault said `development` when the
      /// session started), a node that has not started its session, or
      /// one that listens to nobody (a chain in the tester, whichever
      /// vault it has). On every other node it is false. x-http, the only
      /// caller, goes by it for what a node does that no admin has set
      /// (whether visitors must sign in), on every request: it reads
      /// AdminRunRow and asks nothing of the vault.
      bool isTestNode();
   };
   PSIO_REFLECT(XAdmin,
                method(isAdmin, account, socket, forwardedFor),
                method(checkAuth, req, socket),
                method(serveSys, req, socket),
                method(startSession),
                method(options),
                method(isTestNode))
   PSIBASE_REFLECT_TABLES(XAdmin, XAdmin::Subjective, XAdmin::Session)

   /// The CORS headers by which the admin page, and no other, may use a
   /// local service on that service's own host: empty unless the request's
   /// Origin is the admin host's. The page presents a token in the
   /// Authorization header, which `Access-Control-Allow-Headers: *` does
   /// not cover, so the headers are named. `methods`, if given, is what
   /// the route takes.
   inline std::vector<psibase::HttpHeader> adminCors(const psibase::HttpRequest& req,
                                                     std::string_view            methods = {})
   {
      auto headers = psibase::allowCors(req, XAdmin::service);
      if (headers.empty())
         return headers;
      for (auto& h : headers)
      {
         if (h.matches("Access-Control-Allow-Headers"))
            h.value = "Content-Type, Authorization";
         else if (h.matches("Access-Control-Allow-Methods") && !methods.empty())
            h.value = std::string{methods};
      }
      headers.push_back({"Access-Control-Allow-Credentials", "true"});
      return headers;
   }

   /// The answer to a CORS preflight (OPTIONS) of a route that is behind
   /// x-admin's check. It is given before the check: a preflight carries
   /// no credentials and changes nothing, and the answer says only that
   /// the admin page may ask. Any other origin gets no CORS headers, and
   /// its browser goes no further.
   inline psibase::HttpReply adminPreflight(const psibase::HttpRequest& req,
                                            std::string_view            methods)
   {
      return psibase::HttpReply{.headers = adminCors(req, methods)};
   }
}  // namespace LocalService
