#pragma once

#include <psibase/Table.hpp>
#include <psibase/time.hpp>
#include <services/system/AuthSig.hpp>
#include <services/user/tokenTypes.hpp>

namespace UserService
{
   namespace InviteNs
   {
      using Spki = SystemService::AuthSig::SubjectPublicKeyInfo;

      struct InviteEventType
      {
         static constexpr std::string_view created        = "created";
         static constexpr std::string_view accepted       = "accepted";
         static constexpr std::string_view accountRedeemed = "accountRedeemed";
         static constexpr std::string_view deleted        = "deleted";
         static constexpr std::string_view expired        = "expired";
      };

      /// An invite object
      struct InviteRecord
      {
         /// The id of the invite (not sequential)
         uint32_t id;

         /// The id of the credential associated with the invite
         uint32_t cid;

         /// The creator of the invite object
         psibase::AccountNumber inviter;

         /// Represents the number of accounts this invite can be used to create
         uint16_t numAccounts;

         /// A flag that represents whether to use hooks to notify the inviter when the invite is updated
         bool useHooks;

         /// The encrypted secret used to redeem the invite
         std::string secret;

         using ByInviter = psibase::CompositeKey<&InviteRecord::inviter, &InviteRecord::id>;
      };
      PSIO_REFLECT(InviteRecord, id, cid, inviter, numAccounts, useHooks, attr(secret, utf8));
      using InviteTable = psibase::
          Table<InviteRecord, &InviteRecord::id, InviteRecord::ByInviter{}, &InviteRecord::cid>;
      PSIO_REFLECT_TYPENAME(InviteTable)

      /// What became of a gift invite
      struct GiftState
      {
         /// Nobody has used it. (It may be past `expires`: then it can no
         /// longer be used, and anybody may send `reclaim`.)
         static constexpr std::uint8_t open = 0;
         /// It created `account`
         static constexpr std::uint8_t used = 1;
         /// The inviter took it back (`delInvite`) before anybody used it
         static constexpr std::uint8_t cancelled = 2;
         /// It ran out unused and what it held went back to the inviter (`reclaim`)
         static constexpr std::uint8_t expired = 3;
      };

      /// The terms of a gift invite (`giftInvite`): what the account it creates is
      /// given, and the favor the inviter shows it by that. Kept after the invite
      /// is used, cancelled or reclaimed, so that whoever follows an old link is
      /// told what became of it. It holds no secret.
      struct GiftRecord
      {
         /// The id of the invite
         uint32_t id;

         /// Who made the invite and paid for it
         psibase::AccountNumber inviter;

         /// The token `fuel` and `gift` are in: the one resources were billed
         /// in when the invite was made. 0 WHERE NOBODY BILLED THEN: there
         /// was no token, and both amounts are 0.
         uint32_t token;

         /// What the new account is given as fuel, in the token's smallest unit
         Quantity fuel;

         /// What the new account is given to spend, in the token's smallest unit
         Quantity gift;

         /// The favor shown, as the `favor` service records it: `fuel + gift`
         /// in the smallest steps of favor's unit `PSI`, which has the network
         /// token's own 4 decimal places (`Invite::favorDecimals`): 200 PSI is
         /// 2,000,000. 0 WHERE NONE IS RECORDED: a host's invite, and every
         /// invite made on a network with no favor service. `favor` is told
         /// of the invite's use where this is not 0, and not otherwise.
         uint64_t favor;

         /// From when on the invite cannot be used
         psibase::TimePointSec expires;

         /// A `GiftState`
         uint8_t state;

         /// The account it created; the null account while there is none
         psibase::AccountNumber account;

         /// Made by a host's sign-up (`hostInvite`) and not by a person: no
         /// favor is recorded when it is used, and `favor` is 0. What a page
         /// reads to know it, with no account's name to compare.
         bool fromHost = false;

         using ByInviter = psibase::CompositeKey<&GiftRecord::inviter, &GiftRecord::id>;
      };
      PSIO_REFLECT(GiftRecord, id, inviter, token, fuel, gift, favor, expires, state, account, fromHost);
      using GiftTable = psibase::Table<GiftRecord, &GiftRecord::id, GiftRecord::ByInviter{}>;
      PSIO_REFLECT_TYPENAME(GiftTable)

   }  // namespace InviteNs
}  // namespace UserService
