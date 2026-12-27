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
      constexpr std::string_view reserveTooSmall =
          "The reserve named for the invite is less than the transaction that creates the account "
          "is expected to cost now";
      constexpr std::string_view reserveTooLarge =
          "The reserve named for the invite is more than twice what the invite service quotes";
      constexpr std::string_view inviteIdTaken   = "Invite ID already taken";
      constexpr std::string_view inviteCorrupted = "Invite is corrupted";
      constexpr std::string_view fprintInvalid   = "Fingerprint is invalid";
      constexpr std::string_view tooManyAccounts =
          "Invite with this many accounts is too expensive to create";
      constexpr std::string_view giftEmpty = "A gift invite gives fuel or a gift: both are zero";
      constexpr std::string_view giftTooLarge =
          "The fuel and the gift together are more than the favor service records as one amount";
      constexpr std::string_view giftFinerThanFavor =
          "The token the fuel and the gift are in has more decimal places than the favor service's "
          "unit PSI: a gift invite's favor is recorded exactly, never rounded, so none is made in "
          "this token";
      constexpr std::string_view favorDNE =
          "The favor service is not installed: a gift invite's favor is recorded there";
      constexpr std::string_view notExpired = "The invite has not expired: only its inviter can delete it";
      constexpr std::string_view notGiftInvite = "Not a gift invite";
   }  // namespace Errors
}  // namespace UserService
