#pragma once

#include <psibase/Rpc.hpp>
#include <psibase/nativeTables.hpp>
#include <psio/json_value.hpp>

#include <functional>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

// The direct admin of a node: one passkey, enrolled with a one-time
// password, and the cookie session a sign-in with it gives
// (gofractally/psibase#2395). Part of x-admin; it uses no other service, so
// it works before a chain exists.
namespace LocalService::AdminLogin
{
   /// The node option that forgets the passkey when the node starts
   inline constexpr std::string_view resetOption = "--admin-reset-passkey";

   /// Run when the node starts. With `reset`, forgets the enrolled passkey,
   /// every session and the spent-password record. Always forgets the
   /// wrong-try count and the outstanding challenges. Returns what to
   /// write to the log, if anything. Neither the password nor anything
   /// derived from it is in the message.
   std::optional<std::pair<psibase::LogMessage::Severity, std::string>> onStart(bool reset);

   /// Asked BEFORE onStart when the node was started with the reset
   /// option: why it must not start, or nothing if it may. The passkey is
   /// what opens the node's vault; once the vault is made (its state is
   /// not `none`), forgetting the passkey would lose every key and secret
   /// in it. Nothing has been forgotten when this is asked.
   std::optional<std::string> resetRefusal();

   /// For a node that listens on a TCP address, asked after onStart: why
   /// it must not start, as a message for the operator, or nothing if it
   /// may. It may if a passkey is enrolled, or if the environment holds a
   /// one-time password that can enrol one (16 to 256 characters, not
   /// used already). `adminUrl` is where the admin page is; `reset` says
   /// that the passkey was just forgotten. The password is not in the
   /// message.
   std::optional<std::string> startRefusal(bool reset, const std::string& adminUrl);

   /// Whether this is a test node: one started with --insecure-test-mode,
   /// whose vault says `development` (rust/node/psinode/VAULT.md, section
   /// 9). The node refuses that option on any listener beyond this machine
   /// and on any host name others resolve. It is the one case in which the
   /// node's UNIX socket is an admin by itself, and in which a node with a
   /// TCP listener starts with no way to get a passkey. A vault that is
   /// locked, not made, or unlocked by a passkey is not one.
   bool development();

   /// True if the request carries a valid `__Host-ADMIN` session for the
   /// admin host and is the admin page's own, whatever its method: the
   /// browser says it came from a page of the admin host (Sec-Fetch-Site:
   /// same-origin), or, where it says nothing of that, its Origin is the
   /// admin host's own. A request another host's page caused, an address
   /// typed for a route that is an admin's, and a caller that says nothing
   /// of where it is from are not.
   bool authorizes(const psibase::HttpRequest& req);

   /// Whether a request whose authority is a cookie (which a browser adds
   /// by itself to what any page of this network asks) may act on it,
   /// whatever its method: on the admin host, the rule of `authorizes`
   /// (the admin page's own request); on another host of the node, a
   /// request whose Origin is the admin host's own or that host's, or
   /// that a page of that host itself made. For any other cookie that
   /// names an admin.
   bool cookieMayAct(const psibase::HttpRequest& req);

   /// True if the request carries a live `Bearer padm.<token>` and may act
   /// on it: it is for a host of the node other than the admin host, and
   /// its Origin is the admin host's own origin. On the admin host a token
   /// is nothing. A token that was given to a chain account is live only
   /// while `isNodeAdmin` says that the account is an admin of the node.
   bool tokenAuthorizes(const psibase::HttpRequest&                        req,
                        const std::function<bool(psibase::AccountNumber)>& isNodeAdmin);

   /// The admin session a request carries, if it is a live one
   struct Session
   {
      std::string id;
      /// How long a chain token given to it may last: ten minutes, or
      /// less if the session ends sooner
      std::uint32_t chainTokenSeconds = 0;
   };
   std::optional<Session> sessionOf(const psibase::HttpRequest& req);

   /// Records a chain login token (r-transact's loginFor) that was given
   /// to a session: it is retired when the session is signed out, gives
   /// way to a newer one, or is forgotten by a reset.
   void rememberChainToken(const std::string& session, const std::string& id, std::int64_t exp);

   /// The routes of the node's vault, /vault and under /vault/
   /// (rust/node/psinode/VAULT.md, section 6). `authorized` says whether
   /// the request passes x-admin's admin check: any admin reads the state;
   /// everything else is a passkey session's, from the admin host's own
   /// pages.
   std::optional<psibase::HttpReply> serveVault(const psibase::HttpRequest&  req,
                                                const std::function<bool()>& authorized);

   /// WHO HAS THE NODE'S VAULT ACT, for x-admin's own handlers that ask it
   /// for an admin (the hand-over, Handover.cpp). On a node a passkey
   /// unlocks: the passkey's session the request carries (`credential`,
   /// and `session`, the session's id), from the admin host's own pages;
   /// what it asks of the vault needs a touch. On a test node
   /// (--insecure-test-mode) with no such session: no credential and an
   /// empty `session`; the vault asks for no touch there and the request
   /// is the node's socket's. Nothing for anybody else: a chain account
   /// appointed as admin, a token, a socket of a node that is not a test
   /// node.
   struct VaultActor
   {
      std::string                      session;
      std::optional<std::vector<char>> credential;
   };
   std::optional<VaultActor> vaultActor(const psibase::HttpRequest& req);

   /// Spends an admin's touch on ONE signature to come (the vault's
   /// `grant-signature`, VAULT.md section 7): by the keys of `labels`
   /// (`node.account.<name>`, separated by commas), for `purpose`, bound
   /// to `binding` (32 bytes). `touch` is the request's {"nonce", "box"},
   /// which there must be exactly when `actor` has a credential. Nothing
   /// if the vault made the grant; otherwise the reply that says why not.
   /// The touch is used up by this and is kept nowhere.
   std::optional<psibase::HttpReply> grantSignature(const VaultActor&       actor,
                                                    const psio::json_value* touch,
                                                    std::string_view        labels,
                                                    std::string_view        purpose,
                                                    std::span<const char>   binding);

   /// {"error": message}, never kept, readable by no other origin
   psibase::HttpReply refusal(psibase::HttpStatus status, std::string_view message);

   /// The routes under /admin-login/. `authorized` says whether the request
   /// passes x-admin's admin check; the state and the token routes ask it.
   /// `signedInAccount` says which chain account the request is signed in
   /// as, and nothing on the node's own connection: a token asked for with
   /// no admin session is given to that account.
   std::optional<psibase::HttpReply> serve(
       const psibase::HttpRequest&                                   req,
       const std::function<bool()>&                                  authorized,
       const std::function<std::optional<psibase::AccountNumber>()>& signedInAccount);
}  // namespace LocalService::AdminLogin
