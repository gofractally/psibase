#pragma once

#include <psibase/Rpc.hpp>
#include <psibase/psibase.hpp>
#include <psibase/time.hpp>

#include <services/system/Accounts.hpp>
#include <services/system/CommonTables.hpp>
#include <services/user/InviteErrors.hpp>
#include <services/user/InviteTables.hpp>
#include <services/user/Tokens.hpp>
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
         using Tables = psibase::ServiceTables<InviteTable, InitTable, GiftTable>;

         static constexpr auto service = SystemService::Accounts::inviteService;

         Invite(psio::shared_pssz<psibase::Action> action);

         void init();

         /// The escrow type, of this service's own, of an inviter's deposit:
         /// `invite.<inviter>.<kindDeposit>` in the token resources are billed in
         /// (`get_billing_token` of the account that bills: this service names
         /// none, it asks `transact` which service bills). An inviter pays for invites by
         /// transferring into it; `createInvite` draws on it, what an invite did not
         /// use comes back to it, and the inviter withdraws from it when they like.
         static constexpr UserService::TokensKind kindDeposit = UserService::TokensKind::own(0);
         /// The escrow type of what is held for one invite's new accounts:
         /// `invite.<inviter>.<kindHeld>.<tag of the invite id>`. Only this service
         /// moves it.
         static constexpr UserService::TokensKind kindHeld = UserService::TokensKind::own(1);

         /// The `favor` service's unit in which a gift invite's favor is recorded:
         /// `PSI`, favor's own choice (its `INVITE_UNIT`). `favorDecimals` is the
         /// places of `PSI` in favor's table of units (packages/user/Favor/core):
         /// the network token's own 4. `favor` records an invite's favor AS IT IS
         /// GIVEN, a whole number of that unit's smallest steps, and scales
         /// nothing: so this service passes `fuel + gift` in steps of 4 places.
         /// `favorMax`: the most favor records as one amount (its `MAX_AMOUNT`),
         /// a count of those steps.
         static constexpr std::uint8_t     favorDecimals = 4;
         static constexpr std::uint64_t    favorMax      = 9'000'000'000'000'000ull;

         /// Publishes this service's offers for the two escrow types in the token
         /// resources are billed in, so that an inviter's transfer into their
         /// deposit opens it. Anybody may call it, any number of times: send it
         /// ahead of the first deposit (the plugin sends it with every invite).
         /// Refused where there is no such token (nobody bills, or whoever
         /// bills has named none): there is nothing to open a deposit in.
         void openDeposits();

         /// Returns the current minimum cost of creating an invite that can create the specified number of
         /// accounts. Nothing where billing is off, and where nobody bills.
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
         ///               WHERE BILLING IS OFF, AND WHERE NOBODY BILLS, nothing is
         ///               taken and nothing is reserved: the invite is made and used
         ///               with no fuel, and no billing account is asked anything.
         ///
         /// If `useHooks` is true, the caller must be an account with a service deployed on it
         /// that implements the InviteHooks interface.
         uint32_t createInvite(uint32_t              inviteId,
                               std::vector<uint8_t>  payload,
                               uint16_t              numAccounts,
                               bool                  useHooks,
                               UserService::Quantity resources);

         /// Creates an invite that makes ONE account and funds it: a favor the
         /// sender shows the new account. Returns the invite's id.
         ///
         /// - `inviteId`, `payload`: as for `createInvite`
         /// - `fuel`: what the new account is given as fuel (what the account
         ///   that bills holds for it: `VirtualServer::fuelAddress` with that
         ///   account), all of it, however much a standard buffer costs at the time
         /// - `gift`: what the new account is given to spend. It WAITS for the
         ///   account, as every payment to an account that has not accepted the
         ///   token does (`tokens`: nothing lands in a balance without the account's
         ///   own act): the account accepts the token and takes it, its own two
         ///   actions, which its fuel pays for.
         ///
         /// Both are in the token resources are billed in, and both are taken now
         /// from the sender's deposit with this service (`kindDeposit`), with what
         /// the transaction that creates the account is expected to cost
         /// (`getGiftCost`): the deposit must hold `fuel + gift + getGiftCost()`.
         ///
         /// ON A NETWORK THAT KEEPS FAVORS (the account `favor` holds code when
         /// the invite is made): when the invite is used, the `favor` service
         /// records the favor shown: `fuel + gift` in the sender's favor on a
         /// line between the two, in its unit `PSI` (`favorDecimals` places). A
         /// token of fewer places is scaled up to them exactly; in a token of
         /// more places no gift invite is made (`giftFinerThanFavor`): nothing
         /// is rounded. Nor is one made of more than `favorMax` in all
         /// (`giftTooLarge`). It is an accounting of good will, which nothing
         /// enforces.
         ///
         /// ON A NETWORK WITH NO FAVOR SERVICE (the base system has none) the
         /// invite is made all the same and gives what it gives: its record
         /// holds no favor (0), nothing is called when it is used, and the
         /// token may have any number of places. `fuel` and `gift` are each
         /// held to `favorMax` on every network.
         ///
         /// An invite nobody used gives `fuel + gift` back to
         /// the sender's deposit: when the sender deletes it (`delInvite`), or,
         /// once it has expired (a week), when anybody sends `reclaim`. What was
         /// set aside for the creating transaction is not given back: it is the
         /// fuel of the invite's credential, which the billing service keeps.
         ///
         /// WHERE NOBODY BILLS (`transact` names no billing service) there is no
         /// fuel and no token to give in: the invite is made with `fuel` 0 and
         /// `gift` 0, and with those only (`nothingToGiveIn` otherwise). Nothing
         /// is taken from a deposit, its record holds token 0 and no amount,
         /// and it makes its one account like any other.
         ///
         /// The record of it (`getGift`) holds no secret.
         uint32_t giftInvite(uint32_t              inviteId,
                             std::vector<uint8_t>  payload,
                             UserService::Quantity fuel,
                             UserService::Quantity gift);

         /// The invite a host's sign-up makes for somebody who signed up
         /// through it: `giftInvite` in everything (what it takes from the
         /// deposit, what the new account is given, how it ends) but the
         /// favor. A favor is good will between people, and the account a
         /// host signs people up as is not the other side of one: none is
         /// recorded when the invite is used, and its record says
         /// `fromHost`. Any account may send it; it gives up the favor.
         uint32_t hostInvite(uint32_t              inviteId,
                             std::vector<uint8_t>  payload,
                             UserService::Quantity fuel,
                             UserService::Quantity gift);

         /// What `giftInvite` takes from the deposit beyond `fuel + gift`: the fuel
         /// of the invite's credential, which pays for the transaction that creates
         /// the account. Nothing where billing is off, and where nobody bills.
         Quantity getGiftCost();

         /// Called by an invite credential (not a user account) to create the specified
         /// account. The new account is authorized by the specified public key,
         /// which is both its owner key and its active key.
         void createAccount(psibase::AccountNumber account, Spki accountKey);

         /// `createAccount` for an account with an owner key and an active key,
         /// each with the sequence value it was derived with: the account a
         /// sign-up makes (`auth-sig::newAccount`). Called by an invite credential.
         ///
         /// The new account's recovery partner is the account that made the
         /// invite. The caller does not say who: it holds the invite's key and
         /// nothing else, and could name anybody.
         ///
         /// Emits `consumed`.
         void newAccount(psibase::AccountNumber              account,
                         SystemService::AuthSig::KeySpec     owner,
                         SystemService::AuthSig::KeySpec     active);

         /// Redeem an invite for a hashed primary account. Its full spelling
         /// travels to Accounts. The credential and recovery rules are unchanged.
         void newNamed(std::string                     name,
                       SystemService::AuthSig::KeySpec owner,
                       SystemService::AuthSig::KeySpec active);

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

         /// Returns to the inviter's deposit what an EXPIRED invite still holds, and
         /// deletes the invite: `delInvite`, for anybody, once the invite can no
         /// longer be used. The return value contains the refund quantity.
         Quantity reclaim(uint32_t inviteId);

         /// The terms of a gift invite and what became of it; nothing for an id
         /// that never was one. It holds no secret. `account`, the account the
         /// invite made, is told to the invite's maker and to this service's
         /// own accounts; for any other sender it is the null account.
         std::optional<GiftRecord> getGift(uint32_t inviteId);

         /// The gift invites `inviter` made, whatever became of them, by id:
         /// at most `limit` (and never more than 100) of those whose id is
         /// above `after`. Each as `getGift` says it to the sender.
         std::vector<GiftRecord> getGifts(psibase::AccountNumber inviter,
                                          std::optional<uint32_t> after,
                                          uint16_t                limit);

         /// What `inviter`'s deposit with this service holds (`kindDeposit`), in
         /// the token resources are billed in: what its next invite can draw
         /// on, and where an unused invite's funds come back to. Nothing where
         /// there is no such token. For this service's own query service.
         Quantity getDeposit(psibase::AccountNumber inviter);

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
               /// The invite `inviteId`, which `inviter` made, was used: it
               /// created `account`. Emitted once for each account an invite
               /// creates. It is the inviter's to read: stored events are
               /// read by this service's query service alone, which answers
               /// this one (`consumed`) to the inviter's own session and to
               /// nobody else.
               void consumed(uint32_t               inviteId,
                             psibase::AccountNumber inviter,
                             psibase::AccountNumber account);
            };
         };
         // clang-format on

        private:
         void redeem(psibase::AccountNumber          account,
                     std::optional<std::string>      spelling,
                     SystemService::AuthSig::KeySpec owner,
                     SystemService::AuthSig::KeySpec active);
      };

      // clang-format off
      PSIO_REFLECT(Invite,
         method(init),
         method(openDeposits),
         method(getInvCost, numAccounts),
         method(createInvite, inviteId, payload, numAccounts, useHooks, resources),
         method(giftInvite, inviteId, payload, fuel, gift),
         method(hostInvite, inviteId, payload, fuel, gift),
         method(getGiftCost),
         method(createAccount, account, accountKey),
         method(newAccount, account, owner, active),
         method(newNamed, attr(name, utf8), owner, active),
         method(accept, inviteId),
         method(delInvite, inviteId),
         method(reclaim, inviteId),
         method(getGift, inviteId),
         method(getGifts, inviter, after, limit),
         method(getDeposit, inviter),
         method(getInvite, inviteId),
         method(getExpDate, inviteId),
      );
      PSIBASE_REFLECT_HISTORY_EVENTS(Invite,
         method(updated, inviteId, actor, attr(event, utf8)),
         method(consumed, inviteId, inviter, account),
      );
      PSIBASE_REFLECT_TABLES(Invite, Invite::Tables)
      // clang-format on
   }  // namespace InviteNs

}  // namespace UserService
