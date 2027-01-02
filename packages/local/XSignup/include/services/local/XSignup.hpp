#pragma once

#include <array>
#include <cstdint>
#include <optional>
#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/crypto.hpp>
#include <psibase/time.hpp>
#include <services/system/Spki.hpp>
#include <string>
#include <vector>

namespace LocalService
{
   /// One sign-in provider (an OAuth 2.0 authorization-code flow with PKCE).
   ///
   /// `x` and `github` are built in: an operator supplies only `name` and
   /// `client_id`, and the remaining fields take the built-in values. Any
   /// other provider must give every field.
   ///
   /// THE CLIENT SECRET IS NOT HERE. It is in the node's vault under
   /// `x-signup.<name>`, set by an administrator at the admin page with a
   /// touch of the passkey, and read from there when it is used. A provider
   /// whose secret cannot be read (none set, or the vault locked) is not
   /// offered.
   ///
   /// `id_field` and `handle_field` are dot-separated paths into the JSON
   /// the provider's `user_url` returns, e.g. `data.id`.
   struct SignupProvider
   {
      std::string                name;
      std::optional<std::string> label;
      std::optional<std::string> client_id;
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
                   attr(authorize_url, utf8),
                   attr(token_url, utf8),
                   attr(user_url, utf8),
                   attr(scope, utf8),
                   attr(id_field, utf8),
                   attr(handle_field, utf8),
                   attr(token_auth, utf8))
   };

   /// Node policy for letting new people in. A new account enters by an
   /// invitation (gofractally/psibase#2532) of the network's invite
   /// service, which this host signs for a visitor a sign-in provider has
   /// vouched for. What an invitation gives is its campaign's, on chain.
   struct SignupConfig
   {
      /// Whether this host lets new people in at all.
      bool open = false;
      /// The chain account this node signs as, with the key
      /// `x-signup.inviter` of the node's vault (GET /inviter). It is the
      /// recovery partner of the accounts whose auth-sig record names it,
      /// and the account the operator owns the campaign with.
      psibase::AccountNumber inviter{"signup"};
      /// Development only: a provider that vouches for anybody without
      /// checking anything. Never enable on a public node.
      bool                        dev_provider = false;
      std::vector<SignupProvider> providers;
      /// THE INVITE SERVICE THIS HOST SIGNS INVITATIONS FOR: its account on
      /// the network. Left out (the default): the host is closed, and says
      /// that it names none. See XSignup, "A HOST THAT SIGNS INVITATIONS".
      ///
      /// A HAND-OFF BELONGS TO THE SETTINGS IT WAS MADE UNDER: a `PUT
      /// /config` that changes `invite_service` or `campaign` removes every
      /// hand-off made before it, and none of them is redeemed.
      std::optional<psibase::AccountNumber> invite_service;
      /// The campaign account the invitations are issued for. It is this
      /// setting and never a request's. What a campaign gives, for how long
      /// and on what terms is the campaign's, on chain: this service cannot
      /// see it and has no setting for it.
      std::optional<psibase::AccountNumber> campaign;
      /// The most hand-offs one provider identity is given in
      /// `identity_window_seconds`, and that time. Both or neither, each 1
      /// or more.
      std::optional<std::uint32_t> max_per_identity;
      std::optional<std::uint32_t> identity_window_seconds;
      /// The most hand-offs given in all in `all_window_seconds`, whoever
      /// asks, and that time. Both or neither, each 1 or more. While it is
      /// reached the host is closed for now: `/status` says so and `/begin`
      /// begins no sign-up.
      std::optional<std::uint32_t> max_in_all;
      std::optional<std::uint32_t> all_window_seconds;
      PSIO_REFLECT(SignupConfig,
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
   using SignupConfigTable = psibase::Table<SignupConfig, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(SignupConfigTable)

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
      /// What the sign-in is for: nothing for a sign-up's ticket, or the
      /// account whose owner wants this node's inviting account to act as
      /// its recovery partner.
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

   /// An identity a sign-in provider vouched for here. The provider's
   /// tokens are not kept: only its stable user id and public handle.
   ///
   /// `account` is the identity's account, where the record names one. Such
   /// an identity is handed off no more (`has-account`), and the partner
   /// side serves it (XSignup, `/partner/*`). NO SIGN-UP MADE BY A SIGNED
   /// INVITATION RECORDS AN ACCOUNT: this service is not told which account
   /// an invitation made, and nothing here sets `account`.
   struct SignupLink
   {
      std::string                           provider;
      std::string                           subject;
      std::string                           handle;
      std::optional<psibase::AccountNumber> account;
      /// The hand-offs made for this identity in the
      /// `identity_window_seconds` from `window`.
      psibase::TimePointUSec window;
      std::uint32_t          made = 0;
      psibase::TimePointUSec created;
      using Key = psibase::CompositeKey<&SignupLink::provider, &SignupLink::subject>;
      /// The account, or the null account while there is none
      psibase::AccountNumber accountOrNone() const
      {
         return account.value_or(psibase::AccountNumber{});
      }
      using ByAccount = psibase::CompositeKey<&SignupLink::accountOrNone,
                                              &SignupLink::provider,
                                              &SignupLink::subject>;
      PSIO_REFLECT(SignupLink,
                   attr(provider, utf8),
                   attr(subject, utf8),
                   attr(handle, utf8),
                   account,
                   window,
                   made,
                   created)
   };
   using SignupLinkTable =
       psibase::Table<SignupLink, SignupLink::Key{}, SignupLink::ByAccount{}>;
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
   /// whose record names an account, that they are its owner. It lets the
   /// guest have this node's inviting account act once as the account's
   /// recovery partner.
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
   /// the secret's hash. `/ready` and `/ticket/info` take a
   /// ticket only from a browser that shows its secret. Without that,
   /// somebody could complete the provider step as themselves and hand the
   /// ticket to another person. Every ticket is issued to a browser by
   /// `/begin`, so every ticket is bound when it is made; none is bound
   /// later. THE COOKIE'S HOLD ENDS AT THE HAND-OFF: the hand-off value
   /// that `/ready` gives is redeemed at `/invite` by whoever holds it,
   /// once, for ten minutes, and no cookie is asked for there.
   ///
   /// A ticket belongs to a provider identity (a SignupLink, by `provider`
   /// and `subject`) once the provider step is complete. Until then both
   /// are empty: it rides the provider round trip
   /// (SignupAuthRequest::ticket) and is given its identity when the
   /// browser comes back.
   ///
   /// ONE TICKET, ONE HAND-OFF: the first `/ready` that makes the ticket's
   /// hand-off marks it `handedOff`, and no later one makes another.
   ///
   /// `expires` is 60 minutes after the last step; each step moves it.
   struct SignupTicket
   {
      /// The provider step is not complete
      static constexpr std::uint8_t started = 0;
      /// The provider step is complete
      static constexpr std::uint8_t verified = 1;
      /// The ticket's hand-off was made
      static constexpr std::uint8_t handedOff = 2;

      std::string            ticket;
      std::string            provider;
      std::string            subject;
      std::uint8_t           state = started;
      psibase::TimePointUSec expires;
      /// SHA-256 (hex) of the secret in the cookie of the browser the
      /// ticket was issued to. The secret itself is not kept.
      std::string browser;
      using ByExpires = psibase::CompositeKey<&SignupTicket::expires, &SignupTicket::ticket>;
      /// The tickets in one state, the one that expires first at the front:
      /// to bound how many unverified tickets are kept in all
      using ByState = psibase::CompositeKey<&SignupTicket::state,
                                            &SignupTicket::expires,
                                            &SignupTicket::ticket>;
      PSIO_REFLECT(SignupTicket,
                   attr(ticket, utf8),
                   attr(provider, utf8),
                   attr(subject, utf8),
                   state,
                   expires,
                   attr(browser, utf8))
   };
   using SignupTicketTable = psibase::Table<SignupTicket,
                                            &SignupTicket::ticket,
                                            SignupTicket::ByExpires{},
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

   /// The places in XSignup::Subjective of two tables that are no longer in
   /// a node's database. Never opened.
   struct SignupRetired8
   {
      std::uint8_t unused = 0;
      PSIO_REFLECT(SignupRetired8, unused)
   };
   using SignupRetiredTable8 = psibase::Table<SignupRetired8, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(SignupRetiredTable8)
   struct SignupRetired9
   {
      std::uint8_t unused = 0;
      PSIO_REFLECT(SignupRetired9, unused)
   };
   using SignupRetiredTable9 = psibase::Table<SignupRetired9, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(SignupRetiredTable9)

   /// A hand-off: what a host that signs invitations gives the browser of
   /// a visitor a provider vouched for, to take to the invite service's
   /// app. The hand-off value is 32 random bytes, given to the browser
   /// once, in the fragment of an address. THE VALUE IS NOT KEPT: `hash`
   /// is its SHA-256. It belongs to one provider identity (a SignupLink,
   /// by `provider` and `subject`) and is good until `expires`, ten
   /// minutes after it was made. Rows past their time, spent or not, are
   /// removed by the next request that makes or redeems a hand-off on an
   /// open host, and by the next `PUT /config`. A `PUT /config` that
   /// changes the invite service or the campaign removes every row.
   struct SignupHandoff
   {
      psibase::Checksum256   hash;
      std::string            provider;
      std::string            subject;
      psibase::TimePointUSec expires;
      bool                   spent = false;
      using ByExpires = psibase::CompositeKey<&SignupHandoff::expires, &SignupHandoff::hash>;
      PSIO_REFLECT(SignupHandoff, hash, attr(provider, utf8), attr(subject, utf8), expires, spent)
   };
   using SignupHandoffTable =
       psibase::Table<SignupHandoff, &SignupHandoff::hash, SignupHandoff::ByExpires{}>;
   PSIO_REFLECT_TYPENAME(SignupHandoffTable)

   /// How many hand-offs this host made in the `all_window_seconds` from
   /// `window`, whoever they were for. SignupConfig::max_in_all is held
   /// against it.
   struct SignupHandoffCount
   {
      psibase::TimePointUSec window;
      std::uint32_t          in_window = 0;
      PSIO_REFLECT(SignupHandoffCount, window, in_window)
   };
   using SignupHandoffCountTable =
       psibase::Table<SignupHandoffCount, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(SignupHandoffCountTable)

   /// The body of `POST /invite`, PSSZ. `handoff`: the hand-off value as
   /// the browser was given it, exactly 32 bytes (its bytes, not its
   /// base64url text). `temporaryKey`: the key the invitation is for, 65
   /// bytes that begin 0x04 (an uncompressed P-256 point, 04 X Y). This
   /// service checks the first byte and no more: whether the bytes are a
   /// point of the curve is the invite service's check.
   struct SignupInvitationRequest
   {
      std::vector<char>            handoff;
      std::array<std::uint8_t, 65> temporaryKey;
      PSIO_REFLECT(SignupInvitationRequest, handoff, temporaryKey)
   };

   /// The answer of `POST /invite`, PSSZ: three members, in this order.
   ///
   /// `refused` is 0 for an invitation that was signed. Any other value
   /// is the invite service's own code for why it made none, handed on as
   /// it came (AsksInvite::HostStatement::refused, the same type): this
   /// service gives the codes no meaning and no words. Nothing was signed
   /// then, and `statement` and `signature` are empty.
   ///
   /// `statement`: the invitation statement as the invite service built
   /// it, not read here. `signature`: the issuer key's signature over the
   /// digest the invite service returned with it, 64 bytes, r then s, s
   /// in the lower half.
   struct SignupInvitation
   {
      std::uint16_t     refused = 0;
      std::vector<char> statement;
      std::vector<char> signature;
      PSIO_REFLECT(SignupInvitation, refused, statement, signature)
   };

   /// Signs the invitation a new person enters by, keeps the encrypted
   /// account lists of passkey holders, and lets the node's inviting
   /// account act as the recovery partner of an account that a provider
   /// identity's record names. NO SIGN-UP MADE BY A SIGNED INVITATION
   /// RECORDS AN ACCOUNT FOR ITS IDENTITY (SignupLink::account): the
   /// partner side serves only an identity whose record names one.
   ///
   /// EVERY NEW ACCOUNT ENTERS BY AN INVITATION (gofractally/psibase#2532).
   /// This service creates no account and sends nothing to the chain for
   /// one. A visitor proves who they are to a sign-in provider; within the
   /// operator's limits that makes them eligible for an invitation of the
   /// network's invite service, which THIS HOST SIGNS and the invite
   /// service redeems. No provider token or secret goes on chain, and the
   /// chain does not know which identity an account was invited for.
   ///
   /// A HOST THAT SIGNS INVITATIONS. The operator names the invite
   /// service of the network that this host signs invitations for
   /// (SignupConfig::invite_service). This service names none itself: the
   /// account is the operator's setting. Signing needs all of this: the
   /// service's account, holding code on this network; the campaign
   /// account; both limits, each with its window; and THE ISSUER KEY,
   /// `x-signup.issuer` in the node's vault, a P-256 key the vault makes
   /// at its first use. The key signs invitation digests and nothing else.
   /// While one of them is missing, or the vault is locked, sign-up is
   /// closed, and `/status` (`why`), `/begin`, `/invite` and `/issuer` say
   /// which in one sentence.
   ///
   /// The provider round trip ends in a HAND-OFF: the first `GET
   /// /ready?ticket=` from the browser the ticket was issued to counts
   /// one against both limits, makes a hand-off value for the ticket's
   /// identity (SignupHandoff), marks the ticket and redirects (303) to
   /// Home with the invite service's app open,
   /// `home.<network>/@<invite_service>/i/new#host=<the value, base64url
   /// without padding>`. The value is in the fragment only, and nothing of
   /// the provider identity is in the address. ONE TICKET MAKES ONE
   /// HAND-OFF: a later load of the same ticket makes nothing and counts
   /// nothing (`used`). The limits count provider-vouched sign-ups that
   /// reached the hand-off, redeemed or not.
   ///
   /// That app makes a temporary key and brings both to `POST /invite`.
   /// This service spends the hand-off, asks the invite service for the
   /// invitation statement of that key in the operator's campaign
   /// (`hostStatement`, XSignupAsksInvite.hpp), signs the digest the
   /// service returns with the issuer key, and answers statement and
   /// signature. THIS SERVICE HOLDS NO COPY OF THE STATEMENT'S LAYOUT: it
   /// reads none of the statement's bytes and signs no bytes a page sent.
   ///
   /// HTTP interface (host `x-signup.`). Replies are JSON, with bytes as
   /// hex, and an error is `{"error": text}` (with `"code"` where one is
   /// listed); `/invite` alone speaks PSSZ and says an error as one plain
   /// sentence. Who may read an answer (CORS): the supervisor's pages,
   /// for what a guest asks (`/status`, `/check_name`, `/oauth/start`,
   /// `/oauth/finish`, `/list/`, `/partner/`); this host's own page, for
   /// `/begin` and `/ticket/info`; the pages of the configured invite
   /// service, for `/invite`.
   ///
   /// - `GET /status`: what is offered, and the caller's own state:
   ///   `{open, why, providers: [{name, label}], guest, recovery: {account,
   ///   valid_seconds} | null, inviter, host, invite_service}`. `open`:
   ///   the host is set to let people in and has all that signing an
   ///   invitation needs, and its limit on all is not reached. `why`:
   ///   while it is set so and is not open, the sentence for what is
   ///   missing (no invite service named; that service not on this
   ///   network; no campaign; no limits; the vault locked or giving no
   ///   P-256 key), or the sentence that it is closed for now (`max_in_all`
   ///   is reached in its window); empty otherwise.
   ///   `invite_service`: the account of the invite service the operator
   ///   named (SignupConfig::invite_service), or null while none is
   ///   named. It is the setting as stored, whether or not sign-up is
   ///   open, and never a value a request brought: the one app that may
   ///   ask this host for an invitation.
   /// - `GET /check_name?name=`: `{ok, problem, taken}`.
   /// - `POST /oauth/start {provider, browser, resume, purpose: "recover",
   ///   account}`: begins a provider sign-in by which the calling guest
   ///   proves to be the owner of `account`; returns `{url, recovery}`
   ///   (`url` is where to send the browser, empty when nothing more is
   ///   needed). `browser` is the SHA-256 (hex) of a secret the page keeps.
   /// - `GET /oauth/callback`: where the provider returns the browser. For
   ///   a recovery it records the result and sends the browser back to the
   ///   sign-in page; for a sign-up's ticket see `/begin`.
   /// - `POST /oauth/finish {state, secret}`: the same guest, showing the
   ///   secret, completes a recovery sign-in. Only the browser that started
   ///   a sign-in can finish it. Replies `{recovery: {account,
   ///   valid_seconds}}`.
   /// - `GET /list/<locator>`: `{blob, version}`, or 404. No session.
   /// - `PUT /list/<locator> {blob, key, version, sig}`: stores an account
   ///   list. Needs the guest session of `key`. The first identity to write
   ///   a locator owns it; an identity keeps a few lists at most and its
   ///   writes are rate limited (503 with Retry-After). See `listMessage`
   ///   in XSignup.cpp for what is signed.
   /// - `POST /partner/confirm|reject|end-pause {account}` and
   ///   `POST /partner/unfreeze {account, owner: {key, seq}, active: {key,
   ///   seq}}`: with a recovery grant for `account`, `{transaction,
   ///   valid_seconds}`: a transaction signed by the inviting account that
   ///   calls auth-sig's confirm, reject, endPause or unfreezeWith. The
   ///   grant is used up. It expires `valid_seconds` (8) after the time of
   ///   the node's head block: send it at once. A grant is given for an
   ///   account that the record of the provider identity signed in with
   ///   names (SignupLink::account).
   /// - `GET /`, `/how.js`, `/common.js`, `/signup.css`: the service's own
   ///   page (`ui/src`), which is part of its code. It asks only this
   ///   host. It comes with `Referrer-Policy: no-referrer` and a content
   ///   policy that allows nothing but this host's own scripts, styles
   ///   and requests.
   /// - `GET /ready?ticket=<ticket>`: where the provider round trip ends.
   ///   It is no page. With no ticket, or one that is not known, it
   ///   redirects (303) to `/`. For a ticket that is known, from a browser
   ///   that does not show the ticket's cookie, it redirects (303) to
   ///   `/?provider_error=other-browser`. From the browser that holds the
   ///   ticket's cookie it is the hand-off (above), or a redirect (303) to
   ///   `/?provider_error=used` (the ticket's hand-off was made already;
   ///   said before anything else of the ticket), `closed` (the host is
   ///   not set to let people in, or lacks something for signing),
   ///   `limit-identity` or `limit-all` (a limit of the operator's is
   ///   reached; nothing is made), `has-account` (the identity's record
   ///   names an account), `timeout` (the ticket has expired) or `unknown`
   ///   (its provider step is not complete).
   /// - `POST /begin {provider}`, from this host's own page only (Origin),
   ///   with no session: the first request of a sign-up. `{ticket, url}`:
   ///   a new ticket, and the provider's page to send the browser to, or
   ///   null for a provider that has none (the development provider: the
   ///   ticket is verified already). It sets the ticket's cookie,
   ///   `__Host-SIGNUP-T-<8 hex digits from the ticket>=<secret>; Path=/;
   ///   Secure; HttpOnly; SameSite=Lax; Max-Age=<the seconds the ticket has
   ///   left>`. With a provider's page it also sets a cookie,
   ///   `__Host-SIGNUP-<8 hex digits from the state>`, for the ten
   ///   minutes the round trip may take. The provider sends the browser
   ///   back to `/oauth/callback`, which takes the provider's answer for
   ///   the ticket, from the browser that holds the cookie only, and
   ///   redirects (303) to `/ready?ticket=<ticket>`, or on failure to
   ///   `/?provider_error=cancelled|timeout|refused|has-account|
   ///   other-browser` (`refused`: the provider answered, and not with what
   ///   was asked for; `timeout`: it could not be reached or did not answer
   ///   in time).
   ///   Another browser gets `other-browser` and changes nothing.
   ///   No sign-up is begun, and no ticket is made, on a host that is not
   ///   set to let people in (403), nor on one that lacks something for
   ///   signing or has reached `max_in_all` in its window: 503 with the
   ///   sentence `/status` says as `why`.
   /// - `POST /ticket/info {ticket}`, from this host's own page only:
   ///   `{state: "started"|"verified"|"used", handle, provider (its
   ///   label)}` (`used`: the ticket's hand-off was made); 404 for a
   ///   ticket that is not known, 410 for one that has expired (its cookie
   ///   is cleared), and 403 `{"error": text, "code": "other-browser"}`
   ///   for one whose cookie the request does not show. An answer about
   ///   the ticket sets its cookie again for the time the ticket has
   ///   left.
   /// - `POST /invite`, from the pages of the configured invite service
   ///   only (Origin `<invite_service>.<network>`, exactly; the answer
   ///   names that origin): SIGNS ONE INVITATION FOR ONE HAND-OFF. The
   ///   body is a SignupInvitationRequest and the answer a
   ///   SignupInvitation, both PSSZ (`application/octet-stream`), never
   ///   JSON and never hex. The hand-off is spent by the first request
   ///   that shows it, whatever comes of that request; the invite service
   ///   is then asked for the statement of `temporaryKey` in the
   ///   operator's campaign (the campaign is the setting, never a value
   ///   of the request), and the digest it returns is signed with the
   ///   issuer key. The answer is 200 with a SignupInvitation: the
   ///   statement and the signature, or, where the invite service made no
   ///   statement, its code in `refused` and nothing signed (the hand-off
   ///   stays spent: the visitor starts again). Both carry the same
   ///   headers, so the invite service's page reads its own code.
   ///   Anything else is an error status with ONE SENTENCE as
   ///   `text/plain`, the first of these that holds: 503 while no invite
   ///   service is named (told whatever the Origin, which is not looked
   ///   at before, and with no CORS header); 403 for any other Origin or
   ///   none; 405 for a method that is not POST (this one as `text/html`
   ///   and with no CORS header); 413 for a body over
   ///   1024 bytes; 400 for a body that is not the record, a hand-off
   ///   that is not 32 bytes, or a key that does not begin 0x04; 503
   ///   while the host is closed or lacks something for signing; 404 a
   ///   hand-off that is not known; 409 one that was used; 410 one that
   ///   has expired (one that was used and has expired says 409). Up to
   ///   here no hand-off is spent. Then: 502 where the invite service's
   ///   answer is over 1024 bytes, is not the record, or says `refused` 0
   ///   with an empty statement; 503 where the vault did not sign. Where
   ///   the invite service aborts the call, the request fails as the node
   ///   fails a request of this service that aborts, and the hand-off
   ///   stays spent. No answer holds a second signature for one hand-off.
   /// - `GET|PUT /config`, `GET /inviter`, `POST /inviter/accept`,
   ///   `GET /issuer`: node administrators only.
   ///   `/config` is a SignupConfig: `{open, inviter, dev_provider,
   ///   providers, invite_service, campaign, max_per_identity,
   ///   identity_window_seconds, max_in_all, all_window_seconds}`; a PUT
   ///   may leave out any member, which then has its default (the six of
   ///   a host that signs invitations: none; a limit without its window,
   ///   a window without its limit, and a limit or a window of 0 are
   ///   refused, 400 with a sentence that names the member). A PUT that
   ///   changes `invite_service` or `campaign` removes every hand-off
   ///   made before it. The GET also says `oauth_callback`: the address a
   ///   sign-in provider is to be given as this service's (what an
   ///   operator registers at the provider), as this service sends it.
   ///   `/inviter`: `{account, key, unavailable, exists, account_key,
   ///   ready}`: the inviting account; the public key this node signs as
   ///   it with, or, while the vault gives none, why (`unavailable`);
   ///   whether the account exists on chain, and the active key it has
   ///   there; and `ready`: it exists with this node's key.
   ///   `POST /inviter/accept`: the inviting account accepts the
   ///   network's token (`tokens.accept` and `setState`, signed here and
   ///   handed to the node), so that payments to it land in its balance:
   ///   its own act, which only this node can sign. Where nobody bills
   ///   there is no token to accept, and it is answered so.
   ///   `/issuer`: `{ready, why, invite_service, campaign, key}`: what a
   ///   host that signs invitations signs with and for. `key`: the issuer
   ///   key's public point, the 65 bytes 04 X Y, to be approved for the
   ///   campaign where the invite service wants it; empty while the vault
   ///   gives none. `ready`: all that signing an invitation needs is
   ///   there; `why`: while it is not, the sentence that says what is
   ///   missing. `invite_service` and `campaign`: the settings, or null.
   ///
   /// What the operator does: names the invite service and the campaign,
   /// sets both limits with their windows, has the issuer key that
   /// `/issuer` shows approved for the campaign where the invite service
   /// asks for that, and sets `open`. For the inviting account: creates
   /// it with the key `/inviter` shows, sends it fuel and asks `POST
   /// /inviter/accept` (where nobody bills: creates the account, and
   /// nothing more). Nothing on chain names either account as special.
   /// What the inviting account holds is all that its key in this node's
   /// vault puts at risk. Both keys are in the node's vault
   /// (`x-signup.issuer`, `x-signup.inviter`): after a restart the node
   /// signs nothing with them, and sign-up says it is not available,
   /// until an administrator signs in.
   struct XSignup : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"x-signup"};
      using Subjective              = psibase::SubjectiveTables<SignupConfigTable,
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
                                                                SignupTicketCountTable,
                                                                SignupRetiredTable8,
                                                                SignupRetiredTable9,
                                                                SignupHandoffTable,
                                                                SignupHandoffCountTable>;
      using Session                 = psibase::SessionTables<SignupPendingRequestTable>;

      auto serveSys(psibase::HttpRequest        request,
                    std::optional<std::int32_t> socket) -> std::optional<psibase::HttpReply>;
      void onToken(std::int32_t socket, psibase::HttpReply reply);
      void onUser(std::int32_t socket, psibase::HttpReply reply);
      void onError(std::int32_t socket, std::optional<psibase::HttpReply> reply);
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
                method(onLate, timer))
   PSIBASE_REFLECT_TABLES(XSignup, XSignup::Subjective, XSignup::Session)
}  // namespace LocalService
