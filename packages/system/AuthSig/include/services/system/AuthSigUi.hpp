#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/emitUi.hpp>
#include <psio/reflect.hpp>
#include <cstdint>

namespace SystemService
{
   namespace AuthSig
   {
      /// What an action changed in an account's record: its number in
      /// PSSZ (Rust `psibase::services::auth_sig::Change`). It says which
      /// action happened, never a key: a reader asks the `account` query
      /// for what the record holds now.
      enum class Change : std::uint8_t
      {
         /// The record was written whole: `newAccount`, `setKeys`
         keys,
         /// `setActive`: the active key was replaced
         active,
         /// `requestOwnerChange`: paused, new keys pending
         ownerChangeRequested,
         /// `requestPartnerChange`: paused, a new partner pending
         partnerChangeRequested,
         /// `requestDelays`: paused, new delays pending
         delaysRequested,
         /// `pause`
         paused,
         /// `freeze`: frozen, whatever was pending dropped
         frozen,
         /// `proposeRecovery`: a recovery request was added
         recoveryProposed,
         /// `confirm`: the pending change took effect, the pause ended
         changeConfirmed,
         /// `reject`: the pending change was dropped, the pause ended
         changeRejected,
         /// `endPause`
         pauseEnded,
         /// `unfreeze`, `unfreezeWith`: new keys installed, normal again
         unfrozen,
         /// `rejectRecovery`: a recovery request was dropped
         recoveryRejected,
      };
      PSIO_REFLECT_ENUM(Change,
                        keys,
                        active,
                        ownerChangeRequested,
                        partnerChangeRequested,
                        delaysRequested,
                        paused,
                        frozen,
                        recoveryProposed,
                        changeConfirmed,
                        changeRejected,
                        pauseEnded,
                        unfrozen,
                        recoveryRejected)

      /// A `Change` is one of its enumerators: any other value is refused
      /// wherever one is read or written.
      inline psio::codec_status changeInRange(const Change& change) noexcept
      {
         if (static_cast<std::uint8_t>(change) <=
             static_cast<std::uint8_t>(Change::recoveryRejected))
            return psio::codec_ok();
         return psio::codec_fail("change out of range", 0, "Change");
      }
   }  // namespace AuthSig
}  // namespace SystemService

PSIO_INVARIANT(SystemService::AuthSig::Change, SystemService::AuthSig::changeInRange)

namespace SystemService
{
   namespace AuthSig
   {
      /// THE UI EVENTS OF `auth-sig` (gofractally/psibase#2593):
      /// declarations only. The Rust form is
      /// `psibase::services::auth_sig::AuthSigUi`: the same numbers and
      /// the same bytes.
      namespace Ui
      {
         /// An action changed the record of `account`; `what` says which.
         /// Sent to the account and to its recovery partner, the one
         /// before the action and the one after it, where it has one: the
         /// accounts the `accountsByPartner` and `requestsForPartner`
         /// queries answer the partner with.
         ///
         /// What time alone does (a pause that runs out, the change that
         /// takes effect with it, a replaced key's window ending) is no
         /// action and has no event: the record a query answers says when
         /// (`stateUntil`, `expires`). `refresh` changes nothing a query
         /// reports and emits nothing.
         struct Changed
         {
            static constexpr unsigned bit = 0;
            psibase::AccountNumber    account;
            Change                    what = Change::keys;
         };
         PSIO_REFLECT(Changed, account, what)
      }  // namespace Ui
   }  // namespace AuthSig
}  // namespace SystemService
