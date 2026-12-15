#pragma once

#include <string_view>

namespace UserService
{
   namespace Errors
   {
      constexpr std::string_view inviteDNE        = "Invite does not exist";
      constexpr std::string_view needUniquePubkey = "Cannot use invite key as account key";
      constexpr std::string_view unauthDelete     = "Only the inviter can delete an invite";
      constexpr std::string_view secretDNE        = "Secret does not exist";
      constexpr std::string_view mustUseInviteCredential =
          "To create a new account, you must accept the invite using the invite credential";
      constexpr std::string_view noActiveCredential = "No active credential";
      constexpr std::string_view credentialMismatch =
          "Missing credential for the specified invite id";
      constexpr std::string_view canOnlyCallCreateAccount = "can only call createAccount";
      constexpr std::string_view outOfNewAccounts = "Invite cannot be used to create more accounts";
      constexpr std::string_view inviteHooksRequired =
          "To enable hooks, the invite creator must be a service that implements the 'InviteHooks' "
          "interface";
      constexpr std::string_view billingTokenDNE =
          "Resource billing is not initialized: there is no token to pay for an invite in";
      constexpr std::string_view notEnoughDeposited =
          "The inviter's deposit with the invite service holds less than the resources named";
      constexpr std::string_view notEnoughResources =
          "Resources provided for the invite are below the required minimum";
      constexpr std::string_view inviteIdTaken   = "Invite ID already taken";
      constexpr std::string_view inviteCorrupted = "Invite is corrupted";
      constexpr std::string_view fprintInvalid   = "Fingerprint is invalid";
      constexpr std::string_view tooManyAccounts =
          "Invite with this many accounts is too expensive to create";
      constexpr std::string_view giftEmpty = "A gift invite gives fuel or a gift: both are zero";
      constexpr std::string_view giftTooLarge =
          "The fuel and the gift together are more than the favor service records as one amount";
      constexpr std::string_view favorDNE =
          "The favor service is not installed: a gift invite's favor is recorded there";
      constexpr std::string_view notExpired = "The invite has not expired: only its inviter can delete it";
      constexpr std::string_view notGiftInvite = "Not a gift invite";
      constexpr std::string_view nameNeedsGift =
          "This name is sold at the name market and this invite carries no gift to buy it with";
      constexpr std::string_view nameGiftToken =
          "This name is sold at the name market for another token than this invite's gift";
      constexpr std::string_view nameGiftTooSmall =
          "This name is sold at the name market and this invite's gift does not cover its price";
      constexpr std::string_view namePriceMismatch =
          "The name market took another amount than the price it quoted";
   }  // namespace Errors
}  // namespace UserService
