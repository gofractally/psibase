#include <psibase/psibase.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/Credentials.hpp>
#include <services/system/VirtualServer.hpp>
#include <services/user/Invite.hpp>
#include <services/user/Tokens2.hpp>
#include "psibase/Actor.hpp"
#include "psibase/Rpc.hpp"
#include "psibase/serveGraphQL.hpp"
#include "psibase/time.hpp"

namespace UserService
{
   namespace InviteNs
   {
      using namespace psibase;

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
         /// number in the token service on `tokens2`; nothing where billing is not
         /// initialized.
         std::optional<std::uint32_t> billingToken() const
         {
            return to<SystemService::VirtualServer>().get_billing_token();
         }

         /// This query returns the current cost of creating an invite, with a 50% buffer added to account for possible
         /// resource cost increases between when the query is made and when the invite is created.
         auto getInviteCost(uint16_t numAccounts) const
         {
            auto id    = to<SystemService::VirtualServer>().get_billing_token();
            auto token = id ? to<Tokens2>().getToken(*id) : std::optional<Tokens2Token>{};
            if (!token.has_value())
            {
               return Decimal{Quantity{0ULL}, Precision{0}};
            }
            auto cost = to<Invite>().getInvCost(numAccounts);
            cost += cost / 2;  // 50% buffer to allow resource cost increase
            return Decimal{cost, Precision{token->precision}};
         }

         auto history(uint32_t inviteId, psio::graphql::page_args page) const
         {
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

         auto serveSys(HttpRequest request) -> std::optional<HttpReply>
         {
            if (auto result = serveSimpleUI<Invite, false>(request))
               return result;

            if (auto result = serveGraphQL(request, Query{}))
               return result;

            return std::nullopt;
         }
      };
      PSIO_REFLECT(RInvite, method(serveSys, request))
      PSIBASE_REFLECT_TABLES(RInvite)
   }  // namespace InviteNs
}  // namespace UserService

PSIBASE_DISPATCH(UserService::InviteNs::RInvite)
