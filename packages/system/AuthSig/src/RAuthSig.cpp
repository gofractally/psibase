#include <services/system/RAuthSig.hpp>

#include <psibase/claims.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/serveGraphQL.hpp>
#include <psibase/servePql.hpp>
#include <psibase/serveSimpleUI.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/HttpServer.hpp>

#include <string>
#include <string_view>

using namespace psibase;
using std::optional;
using std::string;
using std::string_view;
using std::tuple;

namespace SystemService
{
   namespace AuthSig
   {
      // WHAT THE QUERIES HAND OUT. A record as it is stored, except that
      // every key carries `checker`: the id of the code that checks
      // signatures made with the key (psibase::CodeId: the first 8 bytes of
      // the hash of that code), which is what a claim for the key names
      // (doc/consensus/claims-build.md, 3.3 and 3.4, row 1). It is 8 bytes
      // in a packed answer and never an account: the id stored with a key
      // may be of code no account holds any more.
      //
      // The rows are read as the RUST build of `auth-sig` stores them
      // (../service-rs/src/lib.rs: `AuthRecord`, `AuthKey`,
      // `PriorOwnerKey`, `PendingChange`, `RecoveryRequest`), where the
      // first member of a key is those 8 bytes (`verifier: CodeId`). The
      // types of AuthSig.hpp pack to the same bytes, member for member:
      // their `verifier` is declared as an account's number, which is the
      // same 8 bytes, little-endian. `checkerOf` is the one place that
      // reads them as what they are.
      //
      // The member was `verifier`, an account's name. It is gone from the
      // query: a reader that still asks it is refused (no such field) and
      // is never answered with an id under the old name.
      namespace view
      {
         /// A key of an account
         struct AuthKey
         {
            /// The id of the code that checks signatures made with the
            /// key. A claim counts for this key only if it names this id.
            psibase::CodeId      checker = {};
            SubjectPublicKeyInfo key;
            /// See KeySpec::seq
            std::uint64_t seq = 0;
         };
         PSIO_REFLECT(AuthKey, checker, key, seq)

         /// An owner key that was replaced without the recovery partner's
         /// confirmation
         struct PriorOwnerKey
         {
            psibase::CodeId       checker = {};
            SubjectPublicKeyInfo  key;
            std::uint64_t         seq = 0;
            psibase::TimePointSec expires;
            bool                  paused = false;
         };
         PSIO_REFLECT(PriorOwnerKey, checker, key, seq, expires, paused)

         /// A change that was requested and has not taken effect
         struct PendingChange
         {
            ChangeKind                            kind = ChangeKind::ownerKeys;
            std::optional<AuthKey>                owner;
            std::optional<AuthKey>                active;
            std::optional<psibase::AccountNumber> partner;
            std::optional<std::uint32_t>          pauseSeconds;
            std::optional<std::uint32_t>          freezeSeconds;
            psibase::TimePointSec                 requested;
         };
         PSIO_REFLECT(PendingChange,
                      kind,
                      owner,
                      active,
                      partner,
                      pauseSeconds,
                      freezeSeconds,
                      requested)

         /// The record of an account
         struct AuthRecord
         {
            psibase::AccountNumber                account;
            AuthKey                               owner;
            AuthKey                               active;
            std::optional<psibase::AccountNumber> partner;
            std::uint32_t                         pauseSeconds  = 0;
            std::uint32_t                         freezeSeconds = 0;
            AccountState                          state         = AccountState::normal;
            std::optional<psibase::TimePointSec>  stateSince;
            std::optional<psibase::TimePointSec>  stateUntil;
            std::optional<PendingChange>          pending;
            std::vector<PriorOwnerKey>            priorOwners;
            std::uint32_t                         nextRequestId = 1;
         };
         PSIO_REFLECT(AuthRecord,
                      account,
                      owner,
                      active,
                      partner,
                      pauseSeconds,
                      freezeSeconds,
                      state,
                      stateSince,
                      stateUntil,
                      pending,
                      priorOwners,
                      nextRequestId)

         /// Keys proposed for a frozen account
         struct RecoveryRequest
         {
            psibase::AccountNumber account;
            std::uint32_t          id = 0;
            AuthKey                owner;
            AuthKey                active;
            /// The owner key, current or replaced, that signed the proposal
            AuthKey               signedBy;
            psibase::TimePointSec time;
         };
         PSIO_REFLECT(RecoveryRequest, account, id, owner, active, signedBy, time)

         // An account as the queries report it: its record as of the
         // current block (see `effective`), not as it was last written, and
         // the recovery requests waiting for its partner.
         struct AccountStatus
         {
            AuthRecord record;
            /// Keys proposed for the account while it is frozen
            std::vector<RecoveryRequest> recoveryRequests;
            PSIO_REFLECT(AccountStatus, attr(record, psio::graphql::flatten), recoveryRequests)
         };
      }  // namespace view

      namespace
      {
         TimePointSec currentTime()
         {
            return std::chrono::time_point_cast<Seconds>(getStatus().current.time);
         }

         // The 8 bytes stored with a key: the id of its checker's code.
         psibase::CodeId checkerOf(AccountNumber stored)
         {
            psibase::CodeId id;
            for (std::size_t i = 0; i < id.size(); ++i)
               id[i] = static_cast<std::uint8_t>(stored.value >> (8 * i));
            return id;
         }

         view::AuthKey handOut(AuthKey key)
         {
            return {checkerOf(key.verifier), std::move(key.key), key.seq};
         }

         std::optional<view::AuthKey> handOut(std::optional<AuthKey> key)
         {
            if (!key)
               return std::nullopt;
            return handOut(std::move(*key));
         }

         view::RecoveryRequest handOut(RecoveryRequest request)
         {
            return {request.account,
                    request.id,
                    handOut(std::move(request.owner)),
                    handOut(std::move(request.active)),
                    handOut(std::move(request.signedBy)),
                    request.time};
         }

         view::AuthRecord handOut(AuthRecord record)
         {
            view::AuthRecord result{
                .account       = record.account,
                .owner         = handOut(std::move(record.owner)),
                .active        = handOut(std::move(record.active)),
                .partner       = record.partner,
                .pauseSeconds  = record.pauseSeconds,
                .freezeSeconds = record.freezeSeconds,
                .state         = record.state,
                .stateSince    = record.stateSince,
                .stateUntil    = record.stateUntil,
                .nextRequestId = record.nextRequestId,
            };
            if (record.pending)
               result.pending = view::PendingChange{
                   .kind          = record.pending->kind,
                   .owner         = handOut(std::move(record.pending->owner)),
                   .active        = handOut(std::move(record.pending->active)),
                   .partner       = record.pending->partner,
                   .pauseSeconds  = record.pending->pauseSeconds,
                   .freezeSeconds = record.pending->freezeSeconds,
                   .requested     = record.pending->requested,
               };
            result.priorOwners.reserve(record.priorOwners.size());
            for (auto& prior : record.priorOwners)
               result.priorOwners.push_back(view::PriorOwnerKey{
                   checkerOf(prior.verifier), std::move(prior.key), prior.seq, prior.expires,
                   prior.paused});
            return result;
         }

         view::AccountStatus status(AuthRecord stored)
         {
            auto       record  = effective(std::move(stored), currentTime());
            const auto account = record.account;
            const bool frozen  = record.state == AccountState::frozen;
            view::AccountStatus result{handOut(std::move(record)), {}};
            // Requests exist only while an account is frozen.
            if (frozen)
               for (auto row : AuthSig::Tables{AuthSig::service, KvMode::read}
                                   .open<AuthSig::RecoveryTable>()
                                   .getIndex<0>()
                                   .subindex(account))
                  result.recoveryRequests.push_back(handOut(std::move(row)));
            return result;
         }

         auto authTable()
         {
            return AuthSig::Tables{AuthSig::service, KvMode::read}.open<AuthSig::AuthTable>();
         }

         // A page of an index of accounts, each shown as its AccountStatus
         template <typename Index>
         auto accounts(Index                                   index,
                       psio::graphql::key_range<AccountNumber> range,
                       psio::graphql::page_args                page)
         {
            return psio::graphql::paginate(
                psio::graphql::transform(IndexView{std::move(index)},
                                         [](psio::shared_pssz<AuthRecord> row)
                                         { return status(row.unpack()); }),
                range, page, allRows);
         }
      }  // namespace

      struct AuthQuery
      {
         /// Who is signed in to auth-sig's own host; nobody otherwise.
         std::optional<AccountNumber> user;

         // What a list of accounts answers: a page of it or, where the list
         // is not answered, the words it is refused in. The field is then
         // null in the answer, and the answer's errors name it with those
         // words (`psio::graphql::result`).
         using Accounts = psio::graphql::result<psio::graphql::connection<view::AccountStatus>>;

         // WHICH ACCOUNTS A PARTNER STANDS FOR is the partner's to know
         // (gofractally/psibase#2532): an account an invite made has the
         // invite's maker as its partner, and who invited whom is told to
         // the inviter alone. Anybody else, and a request with no session,
         // is refused.
         //
         // THE REFUSAL IS AN ANSWER, NOT AN ABORT (gofractally/psibase#3275).
         // This returns nothing where `partner` is who asks, and otherwise
         // the refusal, which the list's field answers as its failure: the
         // request is answered, with the field null and named in the
         // answer's errors in these words, at both doors. Were the request
         // aborted instead, no reader would be handed an answer: each would
         // be handed its own host's sentence about a request that failed,
         // worded as that host words it, and to tell "you may not be told"
         // from "the node could not answer" it would have to read a
         // sentence for its meaning. A reader of the answer is handed the
         // field and the words (packages/system/AuthSig/record,
         // `NotRecord::Failed`), and the words begin `permission denied`.
         std::optional<psio::graphql::field_error> partnerOnly(AccountNumber partner) const
         {
            if (user.has_value() && *user == partner)
               return std::nullopt;
            return psio::graphql::fail("permission denied: the accounts of the recovery partner '" +
                                       partner.str() + "' are answered to '" + partner.str() +
                                       "' only, signed in to auth-sig");
         }

         /// The accounts whose active key is this key. A text that is no
         /// public key is answered so: the field fails, in words.
         //
         // The text is the asker's, so what it is not is an ANSWER, as a
         // list refused to who is not its partner is (`partnerOnly`): the
         // request is not aborted. The words are the ones
         // `parseSubjectPublicKeyInfo` aborts with for the same text
         // (`readSubjectPublicKeyInfo` says them for both).
         auto accWithKey(string                                  pubkeyPem,
                         psio::graphql::key_range<AccountNumber> range,
                         psio::graphql::page_args                page) const -> Accounts
         {
            auto key = readSubjectPublicKeyInfo(pubkeyPem);
            if (!key.der.has_value())
               return psio::graphql::fail(std::string{key.why});
            return accounts(authTable().getIndex<1>().subindex<AccountNumber>(
                                keyFingerprint(SubjectPublicKeyInfo{std::move(*key.der)})),
                            range, page);
         }

         /// The account as of the current block
         //
         // READ WITHOUT A SESSION by the vault's terminal hand-off
         // (packages/user/Vault, `vault.<root>/cli-login.html`): it asks
         //   { account(name: "...") { state owner { key seq } active { key seq } } }
         // through `/proxy/auth-sig/graphql` on the vault's own host, which
         // reaches this query from nobody. If this query is ever closed to a
         // reader with no session, that page refuses and hands over nothing
         // (packages/user/Vault/README.md).
         auto account(AccountNumber name) const -> std::optional<view::AccountStatus>
         {
            auto row = authTable().get(name);
            if (!row)
               return std::nullopt;
            return status(std::move(*row));
         }

         /// The accounts whose recovery partner is `partner`: for the
         /// partner's own session. Anybody else is answered no list: the
         /// field fails with a message that begins `permission denied`.
         auto accountsByPartner(AccountNumber                           partner,
                                psio::graphql::key_range<AccountNumber> range,
                                psio::graphql::page_args                page) const -> Accounts
         {
            if (auto refused = partnerOnly(partner))
               return std::move(*refused);
            return accounts(authTable().getIndex<2>().subindex<AccountNumber>(partner), range,
                            page);
         }

         /// What is waiting for `partner`: its accounts that are paused, with the change
         /// that is pending if there is one (`pending`; it takes effect by itself at
         /// `stateUntil`), and its accounts that are frozen, with their recovery
         /// requests.
         ///
         /// The accounts are found by the state that is stored. An account whose pause
         /// has run out since its record was last written is still listed, in its
         /// normal state, until its record is written again (`auth-sig::refresh`).
         ///
         /// For the partner's own session, as `accountsByPartner`: these are some of
         /// the same accounts, and anybody else is refused in the same way.
         auto requestsForPartner(AccountNumber                           partner,
                                 psio::graphql::key_range<AccountNumber> range,
                                 psio::graphql::page_args                page) const -> Accounts
         {
            // The null account is where the accounts that wait for nobody are
            // indexed: it is nobody's to ask for, and asking for it is answered
            // so (the field fails, in these words), not aborted.
            if (partner == AccountNumber{})
               return psio::graphql::fail("partner required");
            if (auto refused = partnerOnly(partner))
               return std::move(*refused);
            return accounts(authTable().getIndex<3>().subindex<AccountNumber>(partner), range,
                            page);
         }
      };
      PSIO_REFLECT(AuthQuery,
                   method(accWithKey, pubkeyPem, range, page),
                   method(account, name),
                   method(accountsByPartner, partner, range, page),
                   method(requestsForPartner, partner, range, page)
                   //
      );
      PSIO_TYPE_ATTRS(AuthQuery, psio::graphql::name_as{"Query"})

      std::optional<HttpReply> RAuthSig::serveSys(HttpRequest                  request,
                                                  std::optional<std::int32_t>  socket,
                                                  std::optional<AccountNumber> user)
      {
         // Who is signed in is http-server's word, and nobody else's. (A
         // request another app's page makes through the node,
         // `/proxy/auth-sig/...`, comes from http-server as nobody's.)
         if (getSender() != SystemService::HttpServer::service)
            user.reset();
         // Two doors, one root with the one `user`: who is answered what
         // is the same rule at both. pql first (`POST /pql`,
         // `GET /pql-schema`): a compiled query, answered in bytes, where
         // `checker` is its 8 bytes.
         if (auto result = servePql(request, AuthQuery{user}))
            return result;
         if (auto result = serveGraphQL(request, AuthQuery{user}))
            return result;

         if (auto result = serveSimpleUI<AuthSig, false>(request))
            return result;

         return std::nullopt;

      }  // serveSys
   }  // namespace AuthSig
}  // namespace SystemService

// The connections keep the names they had
template <>
struct psio::graphql::type_name<
    psio::graphql::connection<SystemService::AuthSig::view::AccountStatus>>
{
   static constexpr std::string_view value = "AuthConnection";
};
template <>
struct psio::graphql::type_name<
    psio::graphql::edge<SystemService::AuthSig::view::AccountStatus>>
{
   static constexpr std::string_view value = "AuthEdge";
};

PSIBASE_DISPATCH(SystemService::AuthSig::RAuthSig)
