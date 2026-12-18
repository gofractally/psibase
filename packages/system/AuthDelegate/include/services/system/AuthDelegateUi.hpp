#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/emitUi.hpp>
#include <psio/reflect.hpp>

namespace SystemService
{
   /// THE UI EVENTS OF `auth-delg` (gofractally/psibase#2593): declarations
   /// only. The Rust form is
   /// `psibase::services::auth_delegate::AuthDelegateUi`: the same numbers
   /// and the same bytes.
   namespace AuthDelegateUi
   {
      /// The row of `account` now names `owner` (`setOwner`; `newAccount`
      /// that made the account). Sent to the account, to `owner`, and to
      /// the owner its row named before, if it had one: the accounts an
      /// owner holds change for both.
      struct OwnerSet
      {
         static constexpr unsigned bit = 0;
         psibase::AccountNumber    account;
         psibase::AccountNumber    owner;
      };
      PSIO_REFLECT(OwnerSet, account, owner)
   }  // namespace AuthDelegateUi
}  // namespace SystemService
