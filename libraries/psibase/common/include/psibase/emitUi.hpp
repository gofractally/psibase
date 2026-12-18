#pragma once

// A service's UI events, declared as records (gofractally/psibase#2593).
//
// Each UI event of a service is a reflected record with its number written
// on it:
//
//    struct ManagerSet
//    {
//       static constexpr unsigned bit = 1;
//       psibase::AccountNumber    account;
//       psibase::AccountNumber    manager;
//    };
//    PSIO_REFLECT(ManagerSet, account, manager)
//
// `bit` (0 to 55) is which of the service's events it is: what deployed
// plugins know the event by, so it is never changed or used again. The
// event's data is the PSSZ of the record. This is the C++ form of Rust's
// `#[psibase::ui_events]` enum: a variant `#[bit(n)] Name { fields }` and
// a record with `bit = n` and the same fields are the same event, byte for
// byte.

#include <psibase/api.hpp>
#include <psio/pssz.hpp>
#include <cstdint>
#include <initializer_list>
#include <span>
#include <vector>

namespace psibase
{
   /// Emits `event` to the connections of the accounts in `audience` (at
   /// most `maxUiEventAudience`). It is never public. With nobody to send
   /// it to, nothing is emitted (as Rust's `UiEvents::emit`).
   template <typename E>
   void emitUi(const E& event, std::span<const AccountNumber> audience)
   {
      static_assert(E::bit < eventKindShift);
      if (audience.empty())
         return;
      auto data = psio::to_pssz(event);
      emitUiEvent(std::uint64_t{1} << E::bit, audience, data);
   }

   /// `accounts` in the order given, each once, without the null account:
   /// the audience of an event that concerns several accounts, some of
   /// which may be one account or nobody.
   inline std::vector<AccountNumber> eachOnce(std::initializer_list<AccountNumber> accounts)
   {
      std::vector<AccountNumber> result;
      for (auto account : accounts)
      {
         if (account == AccountNumber{})
            continue;
         bool seen = false;
         for (auto other : result)
            seen = seen || other == account;
         if (!seen)
            result.push_back(account);
      }
      return result;
   }
}  // namespace psibase
