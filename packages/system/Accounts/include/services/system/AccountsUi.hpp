#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/emitUi.hpp>
#include <psio/reflect.hpp>
#include <optional>

namespace SystemService
{
   /// THE UI EVENTS OF `accounts` (gofractally/psibase#2593): declarations
   /// only. The Rust form is `psibase::services::accounts::AccountsUi`:
   /// the same numbers and the same bytes.
   ///
   /// Each is sent to the accounts named below and to nobody else; none is
   /// public. Each is emitted after the rows it reports were written, once
   /// for each time the action succeeds.
   namespace AccountsUi
   {
      /// `account` was made, with `manager` as its manager and no owner row
      /// (`newAccount` that returned true). Sent to the account and to the
      /// sender of `newAccount`.
      struct Created
      {
         static constexpr unsigned bit = 0;
         psibase::AccountNumber    account;
         psibase::AccountNumber    manager;
      };
      PSIO_REFLECT(Created, account, manager)

      /// The manager of `account` is now `manager` (`setManager`; `freeze`,
      /// which makes it `auth-none`; `unfreeze`, which restores it). Sent
      /// to the account.
      struct ManagerSet
      {
         static constexpr unsigned bit = 1;
         psibase::AccountNumber    account;
         psibase::AccountNumber    manager;
      };
      PSIO_REFLECT(ManagerSet, account, manager)

      /// The owner row of `account` now names `owner`; none: the account
      /// has no owner row, its manager is its owner (`setOwner`; `freeze`,
      /// where it removes the row; `unfreeze`, where it restores it). Sent
      /// to the account.
      struct OwnerSet
      {
         static constexpr unsigned             bit = 2;
         psibase::AccountNumber                account;
         std::optional<psibase::AccountNumber> owner;
      };
      PSIO_REFLECT(OwnerSet, account, owner)
   }  // namespace AccountsUi
}  // namespace SystemService
