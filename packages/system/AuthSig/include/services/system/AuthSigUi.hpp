#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/emitUi.hpp>
#include <psibase/time.hpp>
#include <psio/reflect.hpp>
#include <services/system/AuthSig.hpp>
#include <cstdint>
#include <optional>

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
         /// The change that is pending, without the keys of an owner-key
         /// change
         struct PendingNote
         {
            ChangeKind kind = ChangeKind::ownerKeys;
            /// When it was requested
            psibase::TimePointSec requested;
            /// partner: the partner to be, or nothing for none
            std::optional<psibase::AccountNumber> partner;
            /// delays: the delays to be
            std::optional<std::uint32_t> pauseSeconds;
            std::optional<std::uint32_t> freezeSeconds;
         };
         PSIO_REFLECT(PendingNote, kind, requested, partner, pauseSeconds, freezeSeconds)

         /// The recovery request an event is about, without its keys
         struct RequestNote
         {
            std::uint32_t         id = 0;
            psibase::TimePointSec time;
         };
         PSIO_REFLECT(RequestNote, id, time)

         /// A record as of `time`, without its keys
         struct Snapshot
         {
            /// The time of the block the action ran in: what `stateUntil`
            /// is compared with
            psibase::TimePointSec time;
            AccountState          state = AccountState::normal;
            std::uint32_t         pauseSeconds  = 0;
            std::uint32_t         freezeSeconds = 0;
            std::optional<psibase::AccountNumber> partner;
            std::optional<psibase::TimePointSec>  stateSince;
            std::optional<psibase::TimePointSec>  stateUntil;
            std::optional<PendingNote>            pending;
            /// `recoveryProposed`: the request made; `recoveryRejected`:
            /// the one dropped
            std::optional<RequestNote> request;
         };
         PSIO_REFLECT(Snapshot,
                      time,
                      state,
                      pauseSeconds,
                      freezeSeconds,
                      partner,
                      stateSince,
                      stateUntil,
                      pending,
                      request)

         /// An action changed the record of `account`; `what` says which.
         /// Sent to the account, to its recovery partner and to the
         /// partner a pending change names, each as it is after the action
         /// and as it was before it: the accounts the `accountsByPartner`
         /// and `requestsForPartner` queries answer the partner with, and
         /// the partner to be, which no later event tells when the change
         /// takes effect by time. An action that sets what is there
         /// already (`setActive` with the active key) emits nothing.
         ///
         /// What time alone does (a pause that runs out, the change that
         /// takes effect with it, a replaced key's window ending) is no
         /// action and has no event: the record a query answers says when
         /// (`stateUntil`, `expires`). `refresh` changes nothing a query
         /// reports and emits nothing.
         ///
         /// `now` is the record after the action, without its keys: a
         /// page shows the account's state from it and asks nothing. The
         /// keys are read with the `account` query (after `keys`,
         /// `active`, `unfrozen`, and a `changeConfirmed` of an owner-key
         /// change).
         struct Changed
         {
            static constexpr unsigned bit = 0;
            psibase::AccountNumber    account;
            Change                    what = Change::keys;
            std::optional<Snapshot>   now;
         };
         PSIO_REFLECT(Changed, account, what, now)

         /// The snapshot of `r` as of `time`
         inline Snapshot snapshot(const AuthRecord&          r,
                                  psibase::TimePointSec      time,
                                  std::optional<RequestNote> request = std::nullopt)
         {
            Snapshot result{.time          = time,
                            .state         = r.state,
                            .pauseSeconds  = r.pauseSeconds,
                            .freezeSeconds = r.freezeSeconds,
                            .partner       = r.partner,
                            .stateSince    = r.stateSince,
                            .stateUntil    = r.stateUntil,
                            .pending       = std::nullopt,
                            .request       = request};
            if (r.pending)
               result.pending = PendingNote{.kind          = r.pending->kind,
                                            .requested     = r.pending->requested,
                                            .partner       = r.pending->partner,
                                            .pauseSeconds  = r.pending->pauseSeconds,
                                            .freezeSeconds = r.pending->freezeSeconds};
            return result;
         }
      }  // namespace Ui
   }  // namespace AuthSig
}  // namespace SystemService
