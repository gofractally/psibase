#pragma once

#include <psibase/Rpc.hpp>
#include <psibase/psibase.hpp>
#include <psibase/time.hpp>

#include <services/system/Accounts.hpp>
#include <services/system/CommonTables.hpp>
#include <services/user/InviteErrors.hpp>
#include <services/user/InviteTables.hpp>
#include <services/user/Tokens2.hpp>
#include <services/user/tokenTypes.hpp>

namespace UserService
{
   namespace InviteNs
   {
      struct InvPayload
      {
         std::vector<uint8_t> fingerprint;
         std::string          secret;
      };
      PSIO_REFLECT(InvPayload, fingerprint, attr(secret, utf8));

      /// This interface should be implemented by a service that wants to handle hooks from the invite service
      /// to be notified when an event occurs related to an invite.
      struct InviteHooks
      {
         /// Called on the invite creator when the invite is accepted
         void onInvAccept(uint32_t inviteId, psibase::AccountNumber accepter);
      };
      PSIO_REFLECT(InviteHooks, method(onInvAccept, inviteId, accepter))

      /// This service facilitates the creation and redemption of invites
      ///
      /// Invites are generic and their acceptance can, but does not always, result
      /// in the creation of a new account. This service can be used
      /// by third party applications to streamline their user onboarding.
      class Invite : public psibase::Service
      {
        public:
         using Tables = psibase::ServiceTables<InviteTable, InitTable>;

         static constexpr auto service = SystemService::Accounts::inviteService;

         Invite(psio::shared_pssz<psibase::Action> action);

         void init();

         /// The escrow type, of this service's own, of an inviter's deposit:
         /// `invite.<inviter>.<kindDeposit>` in the token resources are billed in
         /// (`VirtualServer::get_billing_token`). An inviter pays for invites by
         /// transferring into it; `createInvite` draws on it, what an invite did not
         /// use comes back to it, and the inviter withdraws from it when they like.
         static constexpr std::uint8_t kindDeposit = UserService::Tokens2::Kind::firstFree;
         /// The escrow type of what is held for one invite's new accounts:
         /// `invite.<inviter>.<kindHeld>.<tag of the invite id>`. Only this service
         /// moves it.
         static constexpr std::uint8_t kindHeld = UserService::Tokens2::Kind::firstFree + 1;

         /// Publishes this service's offers for the two escrow types in the token
         /// resources are billed in, so that an inviter's transfer into their
         /// deposit opens it. Anybody may call it, any number of times: send it
         /// ahead of the first deposit (the plugin sends it with every invite).
         void openDeposits();

         /// Returns the current minimum cost of creating an invite that can create the specified number of
         /// accounts.
         Quantity getInvCost(uint16_t numAccounts);

         /// Creates and stores a new invite object that can be used to create new accounts
         /// Returns the ID of the newly created invite
         ///
         /// Parameters:
         /// - `inviteId` is the id of the invite (could be randomly generated)
         /// - `payload` is a packed payload containing various important invite data like the
         ///             key fingerprint and an encrypted secret.
         /// - `numAccounts` is the number of accounts this invite can be used to create
         /// - `useHooks` is a flag that indicates whether to use hooks to notify the caller when
         ///    the invite is updated
         /// - `resources` is the amount of resources stored in the invite (used when creating
         ///               new accounts), in the token resources are billed in. It is taken from
         ///               the caller's deposit with this service (`kindDeposit`), which must
         ///               hold at least that much. Use the query interface to check the resources
         ///               required for an invite of the specified number of accounts.
         ///
         /// If `useHooks` is true, the caller must be an account with a service deployed on it
         /// that implements the InviteHooks interface.
         uint32_t createInvite(uint32_t              inviteId,
                               std::vector<uint8_t>  payload,
                               uint16_t              numAccounts,
                               bool                  useHooks,
                               UserService::Quantity resources);

         /// Called by an invite credential (not a user account) to create the specified
         /// account. The new account is authorized by the specified public key.
         void createAccount(psibase::AccountNumber account, Spki accountKey);

         /// The sender accepts an invite.
         /// Calling this action also requires that the sender authorizes the transaction with the
         /// proof for the credential associated with the invite.
         void accept(uint32_t inviteId);

         /// Delete the invite and associated data.
         /// Can only be called by the invite creator.
         ///
         /// If the invite was holding a balance of tokens, the tokens are returned to the invite
         /// creator's deposit with this service.
         /// The return value contains the refund quantity.
         Quantity delInvite(uint32_t inviteId);

         /// Called synchronously by other services to retrieve the specified invite record
         std::optional<InviteRecord> getInvite(uint32_t inviteId);

         /// Gets the expiration date of the specified invite
         psibase::TimePointSec getExpDate(uint32_t inviteId);

         // clang-format off
         struct Events
         {
            struct History
            {
               void updated(uint32_t inviteId, psibase::AccountNumber actor, std::string_view event);
            };
         };
         // clang-format on
      };

      // clang-format off
      PSIO_REFLECT(Invite,
         method(init),
         method(openDeposits),
         method(getInvCost, numAccounts),
         method(createInvite, inviteId, payload, numAccounts, useHooks, resources),
         method(createAccount, account, accountKey),
         method(accept, inviteId),
         method(delInvite, inviteId),
         method(getInvite, inviteId),
         method(getExpDate, inviteId),
      );
      PSIBASE_REFLECT_HISTORY_EVENTS(Invite,
         method(updated, inviteId, actor, attr(event, utf8)),
      );
      PSIBASE_REFLECT_TABLES(Invite, Invite::Tables)
      // clang-format on
   }  // namespace InviteNs

}  // namespace UserService
