#pragma once

#include <cstdint>
#include <optional>
#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/time.hpp>
#include <services/system/Spki.hpp>
#include <string>
#include <vector>

namespace LocalService
{
   /// One sign-in provider (an OAuth 2.0 authorization-code flow with PKCE).
   ///
   /// `x` and `github` are built in: an operator supplies only `name`,
   /// `client_id` and `client_secret`, and the remaining fields take the
   /// built-in values. Any other provider must give every field.
   ///
   /// `id_field` and `handle_field` are dot-separated paths into the JSON
   /// the provider's `user_url` returns, e.g. `data.id`.
   struct SignupProvider
   {
      std::string                name;
      std::optional<std::string> label;
      std::optional<std::string> client_id;
      std::optional<std::string> client_secret;
      std::optional<std::string> authorize_url;
      std::optional<std::string> token_url;
      std::optional<std::string> user_url;
      std::optional<std::string> scope;
      std::optional<std::string> id_field;
      std::optional<std::string> handle_field;
      /// `basic`: client credentials in an Authorization header.
      /// `post`: client credentials in the form body.
      std::optional<std::string> token_auth;
      PSIO_REFLECT(SignupProvider,
                   attr(name, utf8),
                   attr(label, utf8),
                   attr(client_id, utf8),
                   attr(client_secret, utf8),
                   attr(authorize_url, utf8),
                   attr(token_url, utf8),
                   attr(user_url, utf8),
                   attr(scope, utf8),
                   attr(id_field, utf8),
                   attr(handle_field, utf8),
                   attr(token_auth, utf8))
   };

   /// Node policy for turning guests into named accounts.
   struct SignupConfig
   {
      /// Whether this node creates accounts at all.
      bool open = false;
      /// The chain account that pays for and signs account creation. Its
      /// key is held by x-keys on this node; see GET /sponsor.
      psibase::AccountNumber sponsor{"signup"};
      /// Development only: a provider that links a guest without checking
      /// anything. Never enable on a public node.
      bool                        dev_provider = false;
      std::vector<SignupProvider> providers;
      PSIO_REFLECT(SignupConfig, open, sponsor, dev_provider, providers)
   };
   using SignupConfigTable = psibase::Table<SignupConfig, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(SignupConfigTable)

   struct SponsorKeyRow
   {
      SystemService::AuthSig::SubjectPublicKeyInfo key;
      PSIO_REFLECT(SponsorKeyRow, key)
   };
   using SponsorKeyTable = psibase::Table<SponsorKeyRow, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(SponsorKeyTable)

   /// A provider sign-in in progress. `state` is the OAuth state value;
   /// `browser` is the SHA-256 (hex) of a secret held only in a cookie of
   /// the browser that started it, so nobody else can finish it.
   struct SignupAuthRequest
   {
      std::string            state;
      std::string            guest;
      std::string            provider;
      std::string            code_verifier;
      std::string            redirect_uri;
      std::string            browser;
      /// Where the sign-in page resumes: its own query string.
      std::string            resume;
      /// The provider's authorization code, once the browser has returned.
      std::optional<std::string> code;
      psibase::TimePointUSec expires;
      /// What the sign-in is for: nothing for signing up, or the account
      /// whose owner wants this node's sponsor to act as its recovery
      /// partner.
      std::optional<psibase::AccountNumber> recover;
      /// The ticket of the sign-up this round trip is for, when it was
      /// started by `/begin`: then there is no guest, `browser` is the
      /// hash of the secret `/begin` set as a cookie, and the provider's
      /// answer is taken when the browser that holds the cookie comes back
      /// (`/oauth/callback`), for that ticket.
      std::optional<std::string> ticket;
      using ByExpires = psibase::CompositeKey<&SignupAuthRequest::expires,
                                              &SignupAuthRequest::state>;
      PSIO_REFLECT(SignupAuthRequest,
                   attr(state, utf8),
                   attr(guest, utf8),
                   attr(provider, utf8),
                   attr(code_verifier, utf8),
                   attr(redirect_uri, utf8),
                   attr(browser, utf8),
                   attr(resume, utf8),
                   attr(code, utf8),
                   expires,
                   recover,
                   attr(ticket, utf8))
   };
   using SignupAuthRequestTable = psibase::Table<SignupAuthRequest,
                                                 &SignupAuthRequest::state,
                                                 SignupAuthRequest::ByExpires{}>;
   PSIO_REFLECT_TYPENAME(SignupAuthRequestTable)

   /// A provider identity linked to a guest. The provider's tokens are not
   /// kept: only its stable user id and public handle.
   ///
   /// `account` is the account created for this identity, once it exists on
   /// chain. `pending` is a name for which a creation transaction was
   /// issued and not yet seen.
   struct SignupLink
   {
      std::string                           provider;
      std::string                           subject;
      std::string                           handle;
      std::string                           guest;
      std::optional<psibase::AccountNumber> account;
      std::optional<psibase::AccountNumber> pending;
      /// The owner key the pending account is being created with. The
      /// account is this link's once it exists with that owner key.
      std::vector<unsigned char>            pending_key;
      psibase::TimePointUSec                pending_until;
      psibase::TimePointUSec                created;
      using Key     = psibase::CompositeKey<&SignupLink::provider, &SignupLink::subject>;
      using ByGuest = psibase::CompositeKey<&SignupLink::guest,
                                            &SignupLink::provider,
                                            &SignupLink::subject>;
      /// The account, or the name it is being created with, or the null
      /// account while there is neither
      psibase::AccountNumber accountOrNone() const
      {
         return account.value_or(pending.value_or(psibase::AccountNumber{}));
      }
      using ByAccount = psibase::CompositeKey<&SignupLink::accountOrNone,
                                              &SignupLink::provider,
                                              &SignupLink::subject>;
      PSIO_REFLECT(SignupLink,
                   attr(provider, utf8),
                   attr(subject, utf8),
                   attr(handle, utf8),
                   attr(guest, utf8),
                   account,
                   pending,
                   pending_key,
                   pending_until,
                   created)
   };
   using SignupLinkTable = psibase::Table<SignupLink,
                                          SignupLink::Key{},
                                          SignupLink::ByGuest{},
                                          SignupLink::ByAccount{}>;
   PSIO_REFLECT_TYPENAME(SignupLinkTable)

   /// A passkey holder's encrypted list of accounts. The node cannot read
   /// it: `locator` and the encryption key both come from the passkey.
   /// `guest` is the passkey identity (the guest id of RTransact's
   /// SessionInfo) whose session first wrote it, and `key` is that
   /// identity's guest key; only they may replace it, and only with a
   /// higher `version`.
   struct SignupAccountList
   {
      /// 32 bytes, lowercase hex
      std::string                locator;
      std::vector<char>          blob;
      std::vector<unsigned char> key;
      std::uint64_t              version = 0;
      std::string                guest;
      /// The lists of one identity, to bound how many it keeps
      using ByGuest = psibase::CompositeKey<&SignupAccountList::guest,
                                            &SignupAccountList::locator>;
      PSIO_REFLECT(SignupAccountList,
                   attr(locator, utf8),
                   blob,
                   key,
                   version,
                   attr(guest, utf8))
   };
   using SignupAccountListTable = psibase::Table<SignupAccountList,
                                                 &SignupAccountList::locator,
                                                 SignupAccountList::ByGuest{}>;
   PSIO_REFLECT_TYPENAME(SignupAccountListTable)

   /// How many account-list writes a passkey identity has attempted in the
   /// current window. A row is dropped once its window has ended.
   struct SignupListWrites
   {
      std::string            guest;
      psibase::TimePointUSec window_start;
      std::uint32_t          writes = 0;
      using ByStart = psibase::CompositeKey<&SignupListWrites::window_start,
                                            &SignupListWrites::guest>;
      PSIO_REFLECT(SignupListWrites, attr(guest, utf8), window_start, writes)
   };
   using SignupListWritesTable = psibase::Table<SignupListWrites,
                                                &SignupListWrites::guest,
                                                SignupListWrites::ByStart{}>;
   PSIO_REFLECT_TYPENAME(SignupListWritesTable)

   /// A guest who has just proved, by signing in with the provider identity
   /// an account was created with, that they are its owner. It lets the
   /// guest have this node's sponsor act once as the account's recovery
   /// partner.
   struct SignupRecoveryGrant
   {
      std::string            guest;
      psibase::AccountNumber account;
      psibase::TimePointUSec expires;
      PSIO_REFLECT(SignupRecoveryGrant, attr(guest, utf8), account, expires)
   };
   using SignupRecoveryGrantTable =
       psibase::Table<SignupRecoveryGrant, &SignupRecoveryGrant::guest>;
   PSIO_REFLECT_TYPENAME(SignupRecoveryGrantTable)

   /// An outbound request to a provider, and the browser waiting on it.
   struct SignupPendingRequest
   {
      std::int32_t socket;
      std::int32_t client;
      std::string  guest;
      std::string  provider;
      std::string  origin;
      /// See SignupAuthRequest::recover
      std::optional<psibase::AccountNumber> recover;
      /// See SignupAuthRequest::ticket. The waiting request is then the
      /// browser's navigation back from the provider, and is answered with
      /// a redirect.
      std::optional<std::string> ticket;
      /// For a ticket's round trip: when the provider is no longer waited
      /// for, and the browser is sent back with `timeout`.
      psibase::MonotonicTimePointUSec deadline;
      /// For a ticket's round trip: the name of the cookie that tied it to
      /// the browser, cleared with the answer.
      std::string cookie;
      PSIO_REFLECT(SignupPendingRequest,
                   socket,
                   client,
                   attr(guest, utf8),
                   attr(provider, utf8),
                   attr(origin, utf8),
                   recover,
                   attr(ticket, utf8),
                   deadline,
                   attr(cookie, utf8))
   };
   using SignupPendingRequestTable =
       psibase::Table<SignupPendingRequest, &SignupPendingRequest::socket>;
   PSIO_REFLECT_TYPENAME(SignupPendingRequestTable)

   /// One sign-up in progress, named by its ticket: 32 random bytes as
   /// base64url without padding (43 characters). The ticket names the
   /// sign-up; it is not the authority for it. The browser the ticket was
   /// issued to is: with the ticket it is given a secret in a cookie,
   /// `__Host-SIGNUP-T-<8 hex digits from the ticket>`, and `browser` keeps
   /// the secret's hash. `/name`, `/ticket/info` and `/finalise` take a
   /// ticket only from a browser that shows its secret. Without that,
   /// somebody could complete the provider step as themselves and hand the
   /// ticket to another person, whose account would then be tied to the
   /// first one's identity. Every ticket is issued to a browser (`/begin`,
   /// `/ticket`), so every ticket is bound when it is made; none is bound
   /// later.
   ///
   /// A ticket belongs to a provider identity (a SignupLink, by `provider`
   /// and `subject`) once the provider step is complete. Until then both
   /// are empty. A ticket made by `/begin` has no guest: it rides the
   /// provider round trip (SignupAuthRequest::ticket) and is given its
   /// identity when the browser comes back. A ticket made by `/ticket` has
   /// the guest session that asked for it, and takes that guest's link as
   /// soon as it has one.
   ///
   /// `expires` is 60 minutes after the last step; each step moves it.
   struct SignupTicket
   {
      /// The provider step is not complete
      static constexpr std::uint8_t started = 0;
      /// The provider step is complete; no account has been asked for, or
      /// the last attempt was given up
      static constexpr std::uint8_t verified = 1;
      /// A creation transaction for `name` was handed to the node and is
      /// awaited until `deadline`
      static constexpr std::uint8_t submitted = 2;
      /// The account `name` exists with the owner key it was asked for with
      static constexpr std::uint8_t created = 3;
      /// The last attempt ended with `error` and `code`
      static constexpr std::uint8_t failed = 4;

      std::string                           ticket;
      std::string                           provider;
      std::string                           subject;
      std::string                           guest;
      std::uint8_t                          state = started;
      /// The name chosen at the first finalise
      std::optional<psibase::AccountNumber> name;
      /// The owner key the account was asked for with. The account is this
      /// ticket's once it exists with that owner key.
      std::vector<unsigned char>            owner_key;
      /// Until when a submitted creation is awaited (the wall clock)
      psibase::TimePointUSec                deadline;
      /// For `failed`: the text for a person, and the code
      std::string                           error;
      std::string                           code;
      psibase::TimePointUSec                expires;
      /// The app the visitor came from and the page in it to go back to, as
      /// `/begin` was given them. Empty for a ticket made by `/ticket`.
      std::string app;
      std::string path;
      /// SHA-256 (hex) of the secret in the cookie of the browser the
      /// ticket was issued to. The secret itself is not kept.
      std::string browser;
      using ByExpires = psibase::CompositeKey<&SignupTicket::expires, &SignupTicket::ticket>;
      /// The tickets of one guest session, to bound how many it keeps
      using ByGuest = psibase::CompositeKey<&SignupTicket::guest, &SignupTicket::ticket>;
      /// The tickets in one state, the one that expires first at the front:
      /// to bound how many unverified tickets are kept in all
      using ByState = psibase::CompositeKey<&SignupTicket::state,
                                            &SignupTicket::expires,
                                            &SignupTicket::ticket>;
      PSIO_REFLECT(SignupTicket,
                   attr(ticket, utf8),
                   attr(provider, utf8),
                   attr(subject, utf8),
                   attr(guest, utf8),
                   state,
                   name,
                   owner_key,
                   deadline,
                   attr(error, utf8),
                   attr(code, utf8),
                   expires,
                   attr(app, utf8),
                   attr(path, utf8),
                   attr(browser, utf8))
   };
   using SignupTicketTable = psibase::Table<SignupTicket,
                                            &SignupTicket::ticket,
                                            SignupTicket::ByExpires{},
                                            SignupTicket::ByGuest{},
                                            SignupTicket::ByState{}>;
   PSIO_REFLECT_TYPENAME(SignupTicketTable)

   /// How many tickets are `started`: kept beside them so that bounding
   /// them does not take counting them.
   struct SignupTicketCount
   {
      std::uint32_t started = 0;
      PSIO_REFLECT(SignupTicketCount, started)
   };
   using SignupTicketCountTable = psibase::Table<SignupTicketCount, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(SignupTicketCountTable)

   /// A finalise request that is held until its ticket's account exists or
   /// its time is up. `client` is the socket of the waiting request.
   struct SignupFinaliseWait
   {
      std::int32_t                    client;
      std::string                     ticket;
      /// The origin the answer names (the vault's)
      std::string                     origin;
      /// When the request is answered whatever has happened
      psibase::MonotonicTimePointUSec deadline;
      PSIO_REFLECT(SignupFinaliseWait, client, attr(ticket, utf8), attr(origin, utf8), deadline)
   };
   using SignupFinaliseWaitTable =
       psibase::Table<SignupFinaliseWait, &SignupFinaliseWait::client>;
   PSIO_REFLECT_TYPENAME(SignupFinaliseWaitTable)

   /// The time of the last look at the held finalise requests that a timer
   /// is set for.
   struct SignupFinalisePoll
   {
      psibase::MonotonicTimePointUSec until;
      PSIO_REFLECT(SignupFinalisePoll, until)
   };
   using SignupFinalisePollTable = psibase::Table<SignupFinalisePoll, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(SignupFinalisePollTable)

   /// Turns a guest into a named account, keeps the encrypted account lists
   /// of passkey holders, and lets the node's sponsor act as the recovery
   /// partner of the accounts it created.
   ///
   /// A guest (see RTransact::getSession) proves who they are to a sign-in
   /// provider, which makes them eligible for one account. The guest then
   /// picks a name and supplies the account's owner and active public keys,
   /// and this service issues a transaction, signed by the node's sponsor
   /// account, that creates the account with them. The guest's browser
   /// submits it. The node never holds a private key of the account, and no
   /// provider token or secret goes on chain. The sponsor, as the creator,
   /// is the account's recovery partner; a user who signs in again with the
   /// same provider identity may have it confirm or reject a pending
   /// change, end a pause, or release a freeze.
   ///
   /// HTTP interface (host `x-signup.`). Replies are JSON; an error is
   /// `{"error": text}`. Bytes are hex. Everything but the administrator
   /// endpoints is readable by the supervisor's pages only (CORS).
   ///
   /// - `GET /status`: what is offered, and the caller's own state:
   ///   `{open, providers: [{name, label}], guest, link: {provider, handle,
   ///   account, pending} | null, accounts: [name], recovery: {account,
   ///   valid_seconds} | null}`.
   /// - `GET /check_name?name=`: `{ok, problem}`.
   /// - `POST /oauth/start {provider, browser, resume, purpose?, account?}`:
   ///   begins a provider sign-in for the calling guest; returns `{url,
   ///   link, recovery}` (`url` is where to send the browser, empty when
   ///   nothing more is needed). `browser` is the SHA-256 (hex) of a secret
   ///   the page keeps. `purpose` is `"signup"` (the default) or
   ///   `"recover"`, which needs `account`.
   /// - `GET /oauth/callback`: where the provider returns the browser. It
   ///   records the result and sends the browser back to the sign-in page.
   /// - `POST /oauth/finish {state, secret}`: the same guest, showing the
   ///   secret, completes the sign-in. Only the browser that started a
   ///   sign-in can finish it. Replies with the link `{provider, handle,
   ///   account, pending}`, or for a recovery `{recovery: {account,
   ///   valid_seconds}}`.
   /// - `POST /create {name, owner: {key, seq}, active: {key, seq}}`:
   ///   `{transaction, valid_seconds}`, the signed creation transaction.
   ///   It expires `valid_seconds` (8) after the time of the node's head
   ///   block, the most the chain accepts of a signer
   ///   (gofractally/psibase#2512): send it at once. One that is refused
   ///   as expired made no account; ask again for the same name, which is
   ///   still held, for a transaction signed anew.
   /// - `GET /list/<locator>`: `{blob, version}`, or 404. No session.
   /// - `PUT /list/<locator> {blob, key, version, sig}`: stores an account
   ///   list. Needs the guest session of `key`. The first identity to write
   ///   a locator owns it; an identity keeps a few lists at most and its
   ///   writes are rate limited (503 with Retry-After). See `listMessage`
   ///   in XSignup.cpp for what is signed.
   /// - `POST /partner/confirm|reject|end-pause {account}` and
   ///   `POST /partner/unfreeze {account, owner: {key, seq}, active: {key,
   ///   seq}}`: with a recovery grant for `account`, `{transaction,
   ///   valid_seconds}`: a transaction signed by the sponsor that calls
   ///   auth-sig's confirm, reject, endPause or unfreezeWith. The grant is
   ///   used up. The transaction expires as `/create`'s does: send it at
   ///   once.
   /// - `GET /`, `/name`, `/how.js`, `/name.js`, `/common.js`,
   ///   `/signup.css`: the service's own pages (`ui/src`), which are part
   ///   of its code. They ask only this host. The pages come with
   ///   `Referrer-Policy: no-referrer` and a content policy that allows
   ///   nothing but this host's own scripts, styles and requests.
   ///   `GET /name?ticket=<ticket>` for a ticket that is known, from a
   ///   browser that does not show the ticket's cookie, is not the page: it
   ///   redirects (303) to `/?app=<app>&path=<path>&provider_error=
   ///   other-browser`. From the browser that holds it, the cookie is set
   ///   again for the time the ticket has left.
   /// - `POST /begin {provider, app, path}`, from this host's own pages
   ///   only (Origin), with no session: the first request of a sign-up.
   ///   `{ticket, url}`: a new ticket that keeps `app` and `path`, and the
   ///   provider's page to send the browser to, or null for a provider
   ///   that has none (the development provider: the ticket is verified
   ///   already). It sets the ticket's cookie,
   ///   `__Host-SIGNUP-T-<8 hex digits from the ticket>=<secret>; Path=/;
   ///   Secure; HttpOnly; SameSite=Lax; Max-Age=<the seconds the ticket has
   ///   left>`. With a provider's page it also sets a cookie,
   ///   `__Host-SIGNUP-<8 hex digits from the state>`, for the ten
   ///   minutes the round trip may take. The provider sends the browser
   ///   back to `/oauth/callback`, which takes the provider's answer for
   ///   the ticket, from the browser that holds the cookie only, and
   ///   redirects (303) to `/name?ticket=<ticket>`, or on failure to
   ///   `/?app=<app>&path=<path>&provider_error=cancelled|timeout|
   ///   has-account|other-browser`. Another browser gets `other-browser`
   ///   and changes nothing.
   /// - `POST /ticket/info {ticket}`, from this host's own pages only:
   ///   `{state: "started"|"verified"|"created", handle, provider (its
   ///   label), app, path, account (when created)}`; 404 for a ticket
   ///   that is not known, 410 for one that has expired (its cookie is
   ///   cleared), and 403 `{"error": text, "code": "other-browser"}` for
   ///   one whose cookie the request does not show. An answer about the
   ///   ticket sets its cookie again for the time the ticket has left.
   /// - `POST /ticket` (a guest session, as `/create`): `{ticket}`, a new
   ///   ticket for the calling guest's sign-up (SignupTicket). It is
   ///   verified at once if the guest has a provider link, and otherwise
   ///   when it gets one. It sets the ticket's cookie as `/begin` does, and
   ///   so its answer (and its preflight) to the supervisor's pages carries
   ///   `Access-Control-Allow-Credentials: true`: a page that asks without
   ///   credentials gets a ticket that nothing accepts.
   /// - `POST /finalise {ticket, name, owner: {key, seq}, active: {key,
   ///   seq}}`: creates the ticket's account. Readable by the vault's pages
   ///   only: the Origin must be `vault.<root>` on the port of the request,
   ///   and anything else is 403. The request must show the ticket's
   ///   cookie, so the vault's page asks with credentials, and the answer
   ///   and the preflight carry `Access-Control-Allow-Credentials: true`
   ///   beside `Access-Control-Allow-Origin: <the vault's origin>` (never
   ///   `*`). This service has the sponsor sign the creation
   ///   transaction and hands it to the node itself (RTransact::submit).
   ///   The answer is 200 `application/x-ndjson`, one JSON object to a
   ///   line, sent when the account exists or after 18 seconds (the life
   ///   of the transaction and ten more). The last
   ///   line is `{"created":true,"account":name}` or `{"error":text,
   ///   "code":code}` with a code of: `name-taken`, `name-invalid`,
   ///   `ticket-unknown`, `ticket-expired`, `not-verified`, `closed`,
   ///   `no-funds`, `not-confirmed`, `other-browser` (the request does not
   ///   show the ticket's cookie; nothing is changed). A line `{"status":text}` comes first
   ///   when a transaction was handed in: words for the visitor to read
   ///   while waiting. 400 is for a body that is
   ///   not the JSON above. Asking again with the same ticket, with or
   ///   without `name`, `owner` and `active`, is answered with where that
   ///   sign-up stands; a ticket creates one account at most. An answer
   ///   that is not held sets the ticket's cookie again for the time the
   ///   ticket has left; `ticket-expired` clears it. The cookie is kept
   ///   when the account is created, so that asking again is answered, and
   ///   lapses with the ticket.
   /// - `GET|PUT /config`, `GET /sponsor`: node administrators only.
   struct XSignup : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"x-signup"};
      using Subjective              = psibase::SubjectiveTables<SignupConfigTable,
                                                                SponsorKeyTable,
                                                                SignupAuthRequestTable,
                                                                SignupLinkTable,
                                                                SignupAccountListTable,
                                                                SignupRecoveryGrantTable,
                                                                SignupListWritesTable,
                                                                // New tables go last: a
                                                                // table's place in this
                                                                // list is its number in a
                                                                // node's database.
                                                                SignupTicketTable,
                                                                SignupTicketCountTable>;
      using Session                 = psibase::SessionTables<SignupPendingRequestTable,
                                                             SignupFinaliseWaitTable,
                                                             SignupFinalisePollTable>;

      auto serveSys(psibase::HttpRequest        request,
                    std::optional<std::int32_t> socket) -> std::optional<psibase::HttpReply>;
      void onToken(std::int32_t socket, psibase::HttpReply reply);
      void onUser(std::int32_t socket, psibase::HttpReply reply);
      void onError(std::int32_t socket, std::optional<psibase::HttpReply> reply);
      /// Run by x-timer while finalise requests are held: answers the ones
      /// whose account exists, whose creation was given up, or whose time
      /// is up.
      void onPoll(std::uint64_t timer);
      /// Run by x-timer when a provider has been waited for long enough
      /// on a ticket's round trip: the request to it is closed, which
      /// sends the waiting browser back to the first page.
      void onLate(std::uint64_t timer);
   };
   PSIO_REFLECT(XSignup,
                method(serveSys, request, socket),
                method(onToken, socket, reply),
                method(onUser, socket, reply),
                method(onError, socket, reply, maxDynamicData(0xffffffff)),
                method(onPoll, timer),
                method(onLate, timer))
   PSIBASE_REFLECT_TABLES(XSignup, XSignup::Subjective, XSignup::Session)
}  // namespace LocalService
