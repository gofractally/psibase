#include <psibase/psibase.hpp>
#include <psibase/serveSite.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/Credentials.hpp>
#include <services/system/HttpServer.hpp>
#include <services/system/Transact.hpp>
#include <services/system/VirtualServer.hpp>
#include <services/user/Invite.hpp>
#include <services/user/Tokens.hpp>
#include "psibase/Actor.hpp"
#include "psibase/Rpc.hpp"
#include "psibase/serveGraphQL.hpp"
#include "psibase/time.hpp"
#include "psibase/nativeTables.hpp"
#include "psibase/webServices.hpp"

namespace UserService
{
   namespace InviteNs
   {
      using namespace psibase;

      // The token resources are billed in, asked of WHOEVER BILLS: the
      // account `transact` names (`Transact::getBillingService`), by the
      // action the invite service's own list states (Invite.cpp, "what an
      // invite service asks of the service that bills"). Nothing where
      // nobody bills, and before whoever bills has named a token. No
      // billing account is named here.
      namespace
      {
         std::optional<std::uint32_t> tokenBilledIn()
         {
            auto billing = to<SystemService::Transact>().getBillingService();
            if (billing == AccountNumber{})
               return std::nullopt;
            return to<SystemService::VirtualServer>(billing).get_billing_token();
         }
      }  // namespace

      struct InviteEvent
      {
         uint32_t      inviteId;
         AccountNumber actor;
         std::string   event;
      };
      PSIO_REFLECT(InviteEvent, inviteId, actor, event);

      struct InviteDetails
      {
         uint32_t      inviteId;
         uint32_t      cid;
         AccountNumber inviter;
         uint16_t      numAccounts;
         bool          useHooks;
         std::string   secret;

         auto expiryDate() const -> std::optional<TimePointSec>
         {
            return to<Invite>().getExpDate(this->inviteId);
         }
         PSIO_REFLECT(InviteDetails,
                      inviteId,
                      cid,
                      inviter,
                      numAccounts,
                      useHooks,
                      secret,
                      method(expiryDate));
      };

      auto toInviteDetails(const InviteRecord& invite)
      {
         return InviteDetails{
             .inviteId    = invite.id,
             .cid         = invite.cid,
             .inviter     = invite.inviter,
             .numAccounts = invite.numAccounts,
             .useHooks    = invite.useHooks,
             .secret      = invite.secret,
         };
      }

      struct Query
      {
         /// Who is signed in to the invite service's own host; nobody otherwise.
         std::optional<AccountNumber> user;

         auto inviteById(uint32_t inviteId) const
         {
            auto invite =
                Invite::Tables(Invite::service, KvMode::read).open<InviteTable>().get(inviteId);
            if (!invite.has_value())
               return std::optional<InviteDetails>{};

            return std::optional<InviteDetails>(toInviteDetails(invite.value()));
         }

         auto invitesByInviter(AccountNumber                      inviter,
                               psio::graphql::key_range<uint32_t> range,
                               psio::graphql::page_args           page) const
         {
            return psio::graphql::paginate(
                psio::graphql::transform(IndexView{Invite::Tables(Invite::service, KvMode::read)
                                                       .open<InviteTable>()
                                                       .getIndex<1>()
                                                       .subindex<uint32_t>(inviter)},
                                         [](psio::shared_pssz<InviteRecord> row)
                                         { return toInviteDetails(row.unpack()); }),
                range, page, allRows);
         }

         /// The token an invite is paid for in: the one resources are billed in. Its
         /// number in the token service on `tokens`; nothing where billing is not
         /// initialized, and where nobody bills.
         std::optional<std::uint32_t> billingToken() const { return tokenBilledIn(); }

         /// This query returns the current cost of creating an invite, with a 50% buffer added to account for possible
         /// resource cost increases between when the query is made and when the invite is created.
         auto getInviteCost(uint16_t numAccounts) const
         {
            auto id    = tokenBilledIn();
            auto token = id ? to<Tokens>().getToken(*id) : std::optional<TokensToken>{};
            if (!token.has_value())
            {
               return Decimal{Quantity{0ULL}, Precision{0}};
            }
            auto cost = to<Invite>().getInvCost(numAccounts);
            cost += cost / 2;  // 50% buffer to allow resource cost increase
            return Decimal{cost, Precision{token->precision}};
         }

         /// What happened to an invite, and by whom: who made it, who
         /// accepted it, WHICH ACCOUNT IT CREATED. The inviter's own
         /// session only: anybody else, and a request with no session, is
         /// refused. (Who the inviter is, is the invite's own record's
         /// word: the record of a gift invite, which is kept, or the
         /// invite itself while it exists. An id with neither has no
         /// inviter, and nobody is answered.)
         auto history(uint32_t inviteId, psio::graphql::page_args page) const
         {
            auto                         tables = Invite::Tables(Invite::service, KvMode::read);
            std::optional<AccountNumber> inviter;
            if (auto gift = tables.open<GiftTable>().get(inviteId))
               inviter = gift->inviter;
            else if (auto invite = tables.open<InviteTable>().get(inviteId))
               inviter = invite->inviter;
            check(user.has_value() && inviter.has_value() && *user == *inviter,
                  "permission denied: the history of an invite is answered to its inviter only, "
                  "signed in to invite");
            return EventQuery<InviteEvent>("history.invite.updated")
                .condition(std::format("inviteId = {}", inviteId))
                .page(std::move(page))
                .query();
         }
      };
      PSIO_REFLECT(Query,
                   method(inviteById, inviteId),
                   method(invitesByInviter, inviter, range, page),
                   method(billingToken),
                   method(getInviteCost, numAccounts),
                   method(history, inviteId, page))

      class RInvite : public Service
      {
        public:
         static constexpr auto service = AccountNumber("invite+1");
         /// Answers this service's pql requests
         static constexpr auto pqlService = AccountNumber("invite+2");

         auto serveSys(HttpRequest                  request,
                       std::optional<std::int32_t>  socket,
                       std::optional<AccountNumber> user) -> std::optional<HttpReply>
         {
            // Who is signed in is http-server's word, and nobody else's.
            if (getSender() != SystemService::HttpServer::service)
               user.reset();
            // The Rust service on `invite+2` (packages/user/Invite/query-service)
            // answers two things for `invite`'s host. The pql door (`POST /pql`,
            // `GET /pql-schema`): pql is served by `psibase::serve_pql`, which
            // C++ does not have; no query is parsed or answered here. And an
            // invite's own address, `/i/<id>` with everything under `/i/`:
            // the page a link opens and the picture a preview shows, both
            // made from the invite's record.
            auto path = request.path();
            if (path == "/pql" || path == "/pql-schema" || path.starts_with("/i/"))
            {
               if (!Native::tables(KvMode::read).open<CodeTable>().get(pqlService))
                  return std::nullopt;
               // With who is signed in: one of its queries (`consumed`) is
               // answered to the inviter alone, and so is which account an
               // invite made, wherever it is said.
               // And with the socket: the invite's page gives its own
               // addresses in the scheme of the connection it was asked on,
               // which `http-server` says of a socket.
               return Actor<ServerInterface>{service, pqlService}.serveSys(std::move(request),
                                                                           socket, user);
            }

            if (auto result = serveSimpleUI<Invite, false>(request))
               return result;

            if (auto result = serveGraphQL(request, Query{user}))
               return result;

            // The app's site (its page, the accept page's script and style,
            // its client plugin and terminal view) is kept in Files: the
            // folder `site` of this account's files (packages/user/Ipfs/
            // SITES.md). An account with a server of its own names its
            // folder itself, here. (Until 2026-12-10 the site was in
            // `sites`, which is deprecated; http still asks `sites` after
            // this server, so a chain whose package is from before that
            // keeps its pages.)
            if (auto result = serveSite(request, "site"))
               return result;

            return std::nullopt;
         }
      };
      PSIO_REFLECT(RInvite, method(serveSys, request, socket, user))
      PSIBASE_REFLECT_TABLES(RInvite)
   }  // namespace InviteNs
}  // namespace UserService

PSIBASE_DISPATCH(UserService::InviteNs::RInvite)
