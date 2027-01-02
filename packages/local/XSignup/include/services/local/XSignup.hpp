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
   /// invite (gofractally/psibase#2532): this service makes the invite, as an
   /// account the node's operator controls, for a visitor a sign-in provider
   /// has vouched for. What the account starts with is what the invite
   /// carries: the operator's setting, at the operator's cost.
   struct SignupConfig
   {
      /// Whether this node invites at all.
      bool open = false;
      /// The chain account that makes the invites and pays for them: their
      /// fuel and gift, and the transactions. It is the new accounts'
      /// inviter (the favor, the inviter's commission) and their recovery
      /// partner. Its key is in the node's vault (`x-signup.inviter`); see GET /inviter.
      psibase::AccountNumber inviter{"signup"};
      /// What a new account is given to spend, in the token resources are
      /// billed in, as a decimal ("100", "2.5"). "0": no gift.
      ///
      /// WHERE NOBODY BILLS (`transact` names no billing service, as on a
      /// default chain of the base system) there is no such token and no
      /// fuel: an invite carries neither. `gift` and `fuel` are then "0" or
      /// left out, a `gift` left out is kept as "0", and one above nothing
      /// is refused when it is written (PUT /config).
      std::string gift = "100";
      /// What a new account is given as fuel, likewise. Left out: one
      /// standard resource buffer at the price of the moment the invite is
      /// made (`std_buffer_cost` of the account that bills).
      std::optional<std::string> fuel;
      /// The most invites made in any 24 hours, whoever asks.
      std::uint32_t max_per_day = 100;
      /// The most invites ever made. Left out: no such limit.
      std::optional<std::uint32_t> max_total;
      /// Development only: a provider that vouches for anybody without
      /// checking anything. Never enable on a public node.
      bool                        dev_provider = false;
      std::vector<SignupProvider> providers;
      /// THE INVITE SERVICE THIS HOST SIGNS INVITATIONS FOR: its account on
      /// the network. Left out (the default): this host signs none, and
      /// what is above is all there is. Set: see XSignup, "A HOST THAT
      /// SIGNS INVITATIONS".
      std::optional<psibase::AccountNumber> invite_service;
      /// The campaign account the invitations are issued for. It is this
      /// setting and never a request's. What a campaign gives, for how long
      /// and on what terms is the campaign's, on chain: this service cannot
      /// see it and has no setting for it.
      std::optional<psibase::AccountNumber> campaign;
      /// The most invitations one provider identity is signed in
      /// `identity_window_seconds`, and that time. Both or neither.
      std::optional<std::uint32_t> max_per_identity;
      std::optional<std::uint32_t> identity_window_seconds;
      /// The most invitations signed in all in `all_window_seconds`,
      /// whoever asks, and that time. Both or neither.
      std::optional<std::uint32_t> max_in_all;
      std::optional<std::uint32_t> all_window_seconds;
      PSIO_REFLECT(SignupConfig,
                   open,
                   inviter,
                   attr(gift, utf8),
                   attr(fuel, utf8),
                   max_per_day,
                   max_total,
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

   /// A provider identity that asked for an invite. The provider's tokens
   /// are not kept: only its stable user id and public handle.
   ///
   /// ONE IDENTITY, ONE ACCOUNT. `invite` is the invite last made for the
   /// identity; `account` is the account that invite created, once it has
   /// (the invite service's record of it says so). While the invite is
   /// open and unused the identity may ask again, a few times a day (the
   /// link's secret is kept by the browser alone, and a lost tab loses it):
   /// the old invite is taken back and a new one made.
   struct SignupLink
   {
      std::string                           provider;
      std::string                           subject;
      std::string                           handle;
      std::optional<psibase::AccountNumber> account;
      std::optional<std::uint32_t>          invite;
      /// The invites made for this identity in the 24 hours from `window`.
      /// On a host that signs invitations: the hand-offs made for it in
      /// the `identity_window_seconds` from `window`.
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
                   invite,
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
   /// an account was invited for, that they are its owner. It lets the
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
   /// ticket to another person, whose account would then be tied to the
   /// first one's identity. Every ticket is issued to a browser by
   /// `/begin`, so every ticket is bound when it is made; none is bound
   /// later.
   ///
   /// A ticket belongs to a provider identity (a SignupLink, by `provider`
   /// and `subject`) once the provider step is complete. Until then both
   /// are empty: it rides the provider round trip
   /// (SignupAuthRequest::ticket) and is given its identity when the
   /// browser comes back.
   ///
   /// `expires` is 60 minutes after the last step; each step moves it.
   struct SignupTicket
   {
      /// The provider step is not complete
      static constexpr std::uint8_t started = 0;
      /// The provider step is complete; no invite has been asked for, or
      /// the last attempt was given up
      static constexpr std::uint8_t verified = 1;
      /// The transaction that makes the invite `invite` was handed to the
      /// node and is awaited until `deadline`
      static constexpr std::uint8_t submitted = 2;
      /// The invite `invite` exists
      static constexpr std::uint8_t invited = 3;
      /// The last attempt ended with `error` and `code`
      static constexpr std::uint8_t failed = 4;

      std::string  ticket;
      std::string  provider;
      std::string  subject;
      std::uint8_t state = started;
      /// The invite asked for with this ticket, and the fingerprint of the
      /// key it was asked for with (hex): asking again with the same key
      /// is answered with the same invite, and makes no other.
      std::optional<std::uint32_t> invite;
      std::string                  fingerprint;
      /// Until when a submitted invite is awaited (the wall clock)
      psibase::TimePointUSec deadline;
      /// For `failed`: the text for a person, and the code
      std::string            error;
      std::string            code;
      psibase::TimePointUSec expires;
      /// SHA-256 (hex) of the secret in the cookie of the browser the
      /// ticket was issued to. The secret itself is not kept.
      std::string browser;
      /// WHERE THE VISITOR WAS GOING before the sign-up, or empty: an app's
      /// account name, `/`, and a page in the app, as text (not percent
      /// encoded). Given once, with `/begin`, and kept only in the one
      /// shape (see `/begin`). This service never goes there: it gives it
      /// to the invite's page for the arrival at Home (`/arrival`).
      std::string next;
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
                   invite,
                   attr(fingerprint, utf8),
                   deadline,
                   attr(error, utf8),
                   attr(code, utf8),
                   expires,
                   attr(browser, utf8),
                   attr(next, utf8))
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

   /// How many invites this node has made: in the 24 hours from `window`,
   /// and in all. The limits of SignupConfig are held against these.
   struct SignupInviteCount
   {
      psibase::TimePointUSec window;
      std::uint32_t          in_window = 0;
      std::uint64_t          total     = 0;
      PSIO_REFLECT(SignupInviteCount, window, in_window, total)
   };
   using SignupInviteCountTable = psibase::Table<SignupInviteCount, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(SignupInviteCountTable)

   /// An invite this node made that it has not finished with: it is looked
   /// at again from `look` on (the chain's time), to take back what an
   /// invite nobody used still holds once it has expired, and to delete the
   /// record of one that was used. `fuel` and `gift` are what it held.
   /// `ticket` is the sign-up it was made for: what that sign-up carries
   /// to the arrival (SignupTicket::next) is found by the invite's id, and
   /// told to the browser that holds the ticket's cookie only.
   struct SignupInvite
   {
      std::uint32_t         id = 0;
      std::uint64_t         fuel = 0;
      std::uint64_t         gift = 0;
      psibase::TimePointSec look;
      std::string           ticket;
      using ByLook = psibase::CompositeKey<&SignupInvite::look, &SignupInvite::id>;
      PSIO_REFLECT(SignupInvite, id, fuel, gift, look, attr(ticket, utf8))
   };
   using SignupInviteTable =
       psibase::Table<SignupInvite, &SignupInvite::id, SignupInvite::ByLook{}>;
   PSIO_REFLECT_TYPENAME(SignupInviteTable)

   /// An invite request that is held until its ticket's invite exists or
   /// its time is up. `client` is the socket of the waiting request.
   struct SignupInviteWait
   {
      std::int32_t                    client;
      std::string                     ticket;
      /// When the request is answered whatever has happened
      psibase::MonotonicTimePointUSec deadline;
      PSIO_REFLECT(SignupInviteWait, client, attr(ticket, utf8), deadline)
   };
   using SignupInviteWaitTable = psibase::Table<SignupInviteWait, &SignupInviteWait::client>;
   PSIO_REFLECT_TYPENAME(SignupInviteWaitTable)

   /// The time of the last look at the held invite requests that a timer
   /// is set for.
   struct SignupInvitePoll
   {
      psibase::MonotonicTimePointUSec until;
      PSIO_REFLECT(SignupInvitePoll, until)
   };
   using SignupInvitePollTable = psibase::Table<SignupInvitePoll, psibase::SingletonKey{}>;
   PSIO_REFLECT_TYPENAME(SignupInvitePollTable)

   /// A hand-off: what a host that signs invitations gives the browser of
   /// a visitor a provider vouched for, to take to the invite service's
   /// app. The hand-off value is 32 random bytes, given to the browser
   /// once, in the fragment of an address. THE VALUE IS NOT KEPT: `hash`
   /// is its SHA-256. It belongs to one provider identity (a SignupLink,
   /// by `provider` and `subject`), is good until `expires`, ten minutes
   /// after it was made, and is removed after that.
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
   /// account act as the recovery partner of the accounts it invited.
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
   /// closed, and `/status` (`why`), `/invite` and `/issuer` say which in
   /// one sentence (`/begin` too, once a service is named).
   ///
   /// The provider round ends in a HAND-OFF: `GET /ready?ticket=`, from
   /// the browser the ticket was issued to, counts one against both
   /// limits, makes a hand-off value for the ticket's identity
   /// (SignupHandoff) and redirects (303) to Home with the invite
   /// service's app open, `home.<network>/@<invite_service>/i/new#host=<the
   /// value, base64url without padding>`. The value is in the fragment
   /// only, and nothing of the provider identity is in the address.
   ///
   /// That app makes a temporary key and brings both to `POST /invite`.
   /// This service spends the hand-off, asks the invite service for the
   /// invitation statement of that key in the operator's campaign
   /// (`hostStatement`, XSignupAsksInvite.hpp), signs the digest the
   /// service returns with the issuer key, and answers statement and
   /// signature. THIS SERVICE HOLDS NO COPY OF THE STATEMENT'S LAYOUT: it
   /// reads none of the statement's bytes and signs no bytes a page sent.
   ///
   /// HTTP interface (host `x-signup.`). Replies are JSON; an error is
   /// `{"error": text}` (with `"code"` where one is listed). Bytes are hex.
   /// Everything but the administrator endpoints and the service's own
   /// pages is readable by the supervisor's pages only (CORS).
   ///
   /// - `GET /status`: what is offered, and the caller's own state:
   ///   `{open, why, providers: [{name, label}], guest, recovery: {account,
   ///   valid_seconds} | null, inviter, host, gift, fuel, unit,
   ///   invite_service}`. `open`: the host is set to invite and has all
   ///   that signing an invitation needs. `why`: while it is set to
   ///   invite and is not open, the sentence for what is missing (no
   ///   invite service named; that service not on this network; no
   ///   campaign; no limits; the vault locked or giving no P-256 key);
   ///   empty otherwise. `gift`, `fuel` and `unit` are empty (what an
   ///   invitation gives is its campaign's, which this service cannot
   ///   see).
   ///   `invite_service`: the account of the invite service the operator
   ///   named (SignupConfig::invite_service), or null while none is
   ///   named. It is the setting as stored, whether or not sign-up is
   ///   open: the one app that may ask this host for an invitation.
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
   ///   the node's head block: send it at once.
   /// - `GET /`, `/ready`, `/how.js`, `/ready.js`, `/common.js`,
   ///   `/signup.css`: the service's own pages (`ui/src`), which are part
   ///   of its code. The first page is reached as
   ///   `/?next=<app>/<page in the app>` (one percent-encoded query value)
   ///   by whoever sends a visitor to sign up on the way somewhere: it
   ///   gives that to `/begin`. They ask only this host. The pages come with
   ///   `Referrer-Policy: no-referrer` and a content policy that allows
   ///   nothing but this host's own scripts, styles and requests.
   ///   `GET /ready?ticket=<ticket>` for a ticket that is known, from a
   ///   browser that does not show the ticket's cookie, is not the page: it
   ///   redirects (303) to `/?provider_error=other-browser`. From the
   ///   browser that holds the ticket's cookie it is not the page either:
   ///   it is the hand-off (above), or a redirect (303) to
   ///   `/?provider_error=closed` (the host is not set to invite, or
   ///   lacks something for signing), `limit-identity` or `limit-all`
   ///   (a limit of the operator's is reached; nothing is made),
   ///   `has-account`, `timeout` (the ticket has expired) or `unknown`
   ///   (its provider step is not complete).
   /// - `POST /begin {provider, next}`, from this host's own pages only
   ///   (Origin), with no session: the first request of a sign-up.
   ///   `next` (it may be left out) is WHERE THE VISITOR WAS GOING: an
   ///   app's account name, `/`, and a page in that app, as text that is
   ///   not percent encoded (`chat/room/5?thread=2`). It is taken here and
   ///   nowhere later, kept with the ticket, and given to the invite's page
   ///   for the arrival at Home (`/arrival`). It has that one shape; one
   ///   that has not is dropped and the sign-up goes on without it: longer
   ///   than 512 bytes, no `/`, a first part that is not an account's name
   ///   in lower case (so no scheme, host or port), `//`, `\`, `@`, `#`, a
   ///   control character, text that is not UTF-8, or a `..` segment
   ///   (written out or as `%2e`) in the page's path. `{ticket, url}`: a
   ///   new ticket, and the provider's page to send the browser to, or null
   ///   for a provider that has none (the development provider: the ticket
   ///   is verified already). It sets the ticket's cookie,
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
   ///   On a host that names an invite service and lacks something for
   ///   signing, no sign-up is begun: 503 with the sentence that says what
   ///   is missing.
   /// - `POST /ticket/info {ticket}`, from this host's own pages only:
   ///   `{state: "started"|"verified", handle, provider (its label)}`; 404
   ///   for a ticket that is not known, 410 for one that has expired (its
   ///   cookie is cleared), and 403 `{"error": text, "code":
   ///   "other-browser"}` for one whose cookie the request does not show.
   ///   An answer about the ticket sets its cookie again for the time the
   ///   ticket has left.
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
   ///   none; 405 for a method that is not POST; 413 for a body over
   ///   1024 bytes; 400 for a body that is not the record, a hand-off
   ///   that is not 32 bytes, or a key that does not begin 0x04; 503
   ///   while the host is closed or lacks something for signing; 404 a
   ///   hand-off that is not known; 409 one that was used; 410 one that
   ///   has expired. Up to here no hand-off is spent. Then: 502 where the
   ///   invite service's answer is over 1024 bytes, is not the record,
   ///   or says `refused` 0 with an empty statement; 503 where the vault
   ///   did not sign. Where the invite service aborts the call, the
   ///   request fails as the node fails a request of this service that
   ///   aborts, and the hand-off stays spent. No answer holds a second
   ///   signature for one hand-off.
   /// - `GET /arrival?invite=<address>`, from the invite service's pages
   ///   only (Origin `invite.<network>`; the answer names that origin and
   ///   allows credentials): WHAT THIS SERVICE ADDS TO THE ARRIVAL of the
   ///   account the invite makes. `{"next": text | null}`: the `next` of
   ///   the sign-up the invite was made for, checked again for its shape
   ///   and percent encoded as ONE query value (every byte but letters,
   ///   digits, `-._~` and `/`), to be written as it is:
   ///   `home.<network>/?welcome=<inviter>&invite=<address>&next=<text>`.
   ///   It is told only to the browser that shows the cookie of the ticket
   ///   that made the invite, while the ticket lives. Any other request,
   ///   an invite this node did not make, or a sign-up that named no
   ///   destination: null. Nothing in an invite's link decides it.
   /// - `GET|PUT /config`, `GET /inviter`, `POST /inviter/accept`,
   ///   `GET /issuer`: node administrators only.
   ///   `/config` is a SignupConfig: `{open, inviter, gift, fuel,
   ///   max_per_day, max_total, dev_provider, providers, invite_service,
   ///   campaign, max_per_identity, identity_window_seconds, max_in_all,
   ///   all_window_seconds}`; a PUT may leave
   ///   out any member, which then has its default (`fuel`, `max_total`
   ///   and the six of a host that signs invitations: none; a limit
   ///   without its window, a window without its limit and a window of 0
   ///   seconds are refused). The GET also says `oauth_callback`: the address a sign-in
   ///   provider is to be given as this service's (what an operator
   ///   registers at the provider), as this service sends it. `/inviter`: `{account, key, ready, made_today, made_total,
   ///   unfinished, balance, deposit, fuel, invite_cost, unit, covers}`:
   ///   the inviting account, the public key this node signs
   ///   as it with, whether the account exists on chain with that key, how
   ///   many invites were made in the current 24 hours and in all, and how
   ///   many of them this node has not finished with (unused, or used and
   ///   not yet deleted). And WHAT THE ACCOUNT HOLDS, so that the operator
   ///   sees it run dry before it has: `balance` (what invites are paid
   ///   out of), `deposit` (what it has with the invite service), `fuel`
   ///   (what its transactions are billed to), `invite_cost` (what one
   ///   invite made now takes: gift, fuel and the invite service's own
   ///   cost), as decimals of the token called `unit`, and `covers`: how
   ///   many more invites that funds, the least of what the balance with
   ///   the deposit pays for and of what the fuel carries (an estimate for
   ///   the fuel). They are asked as the account itself, which this node
   ///   holds the key of in its vault (`x-keys.askAs`): the chain tells them to nobody
   ///   else. Left out while the account is not ready or the network bills
   ///   in no token, and where nobody bills. `POST /inviter/accept`: the
   ///   inviting account
   ///   accepts the network's token (`tokens.accept` and `setState`, signed
   ///   here and handed to the node), so that payments to it land in its
   ///   balance: its own act, which only this node can sign. Where nobody
   ///   bills there is no token to accept, and it is answered so.
   ///   `/issuer`: `{ready, why, invite_service, campaign, key}`: what a
   ///   host that signs invitations signs with and for. `key`: the issuer
   ///   key's public point, the 65 bytes 04 X Y, to be approved for the
   ///   campaign where the invite service wants it; empty while the vault
   ///   gives none. `ready`: all that signing an invitation needs is
   ///   there; `why`: while it is not, the sentence that says what is
   ///   missing. `invite_service` and `campaign`: the settings, or null.
   ///
   /// What the operator does: creates the inviting account with the key
   /// `/inviter` shows, sends it fuel, asks `POST /inviter/accept`, and
   /// then sends it tokens. (Where nobody bills: creates the account, and
   /// nothing more.) Nothing on chain names it as special. What it
   /// holds is all that this node can spend, and all that the key in this
   /// node's vault puts at risk: keep it small and refill it. The key is
   /// `x-signup.inviter` in the node's vault: after a restart the node
   /// signs nothing as the account, and sign-up says it is not available,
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
                                                                SignupInviteCountTable,
                                                                SignupInviteTable,
                                                                SignupHandoffTable,
                                                                SignupHandoffCountTable>;
      using Session                 = psibase::SessionTables<SignupPendingRequestTable,
                                                             SignupInviteWaitTable,
                                                             SignupInvitePollTable>;

      auto serveSys(psibase::HttpRequest        request,
                    std::optional<std::int32_t> socket) -> std::optional<psibase::HttpReply>;
      void onToken(std::int32_t socket, psibase::HttpReply reply);
      void onUser(std::int32_t socket, psibase::HttpReply reply);
      void onError(std::int32_t socket, std::optional<psibase::HttpReply> reply);
      /// Run by x-timer while invite requests are held: answers the ones
      /// whose invite exists, whose making was given up, or whose time is
      /// up.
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
