#pragma once

#include <optional>
#include <psibase/MethodNumber.hpp>
#include <psibase/block.hpp>
#include <psibase/psibase.hpp>
#include <psibase/time.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/Transact.hpp>
#include "psibase/crypto.hpp"

namespace SystemService
{
   struct Credentials : public psibase::Service
   {
      static constexpr auto service           = psibase::AccountNumber("credential");
      static constexpr auto CREDENTIAL_SENDER = psibase::AccountNumber("cred-sys");

      void init();

      void canAuthUserSys(psibase::AccountNumber user);

      bool checkAuthSys(uint32_t                    flags,
                        psibase::AccountNumber      sender,
                        ServiceMethod               action,
                        std::vector<psibase::Claim> claims);

      std::vector<psibase::AccountNumber> getDlgsSys(psibase::AccountNumber sender);

      bool isAuthSys(psibase::AccountNumber              sender,
                     std::vector<psibase::AccountNumber> authorizers);

      bool isRejectSys(psibase::AccountNumber              sender,
                       std::vector<psibase::AccountNumber> rejecters);

      /// Issues a credential
      ///
      /// Parameters:
      /// - `pubkey_fingerprint`: The fingerprint of the credential public key
      /// - `verifier`: The account of the verify service that checks proofs made with the key.
      ///   It must be a verify service of this chain.
      /// - `expires`: The number of seconds until the credential expires
      /// - `allowed_actions`: The actions that the credential is allowed to call on the issuer service
      ///
      /// This action is meant to be called inline by another service.
      /// The caller service is the credential issuer.
      ///
      /// A transaction sent from the CREDENTIAL_SENDER account must include a proof for a claim
      /// that matches the specified public key and names the code `verifier` holds when the
      /// transaction runs.
      uint32_t issue(psibase::Checksum256                      pubkey_fingerprint,
                     psibase::AccountNumber                    verifier,
                     std::optional<uint32_t>                   expires,
                     const std::vector<psibase::MethodNumber>& allowed_actions);

      /// Gets the fingerprint of the specified credential pubkey
      psibase::Checksum256 getFingerprint(uint32_t id);

      /// Gets the `expiry_date` of the specified credential
      std::optional<psibase::TimePointSec> get_expiry_date(uint32_t id);

      /// Gets the `id` of the active credential: the one whose key a claim of
      /// the transaction carries. A claim counts only where it names the code
      /// the credential's verifier holds now, as in `checkAuthSys`.
      std::optional<uint32_t> get_active();

      /// Deletes the specified credential.
      /// Can only be called by the credential's issuer.
      void consume(uint32_t id);
   };

   // clang-format off
   PSIO_REFLECT(Credentials,
      method(init),
      method(canAuthUserSys, user),
      method(checkAuthSys, flags, sender, action, claims),
      method(getDlgsSys, sender),
      method(isAuthSys, sender, authorizers),
      method(isRejectSys, sender, rejecters),
      method(issue, pubkey_fingerprint, verifier, expires, allowed_actions),
      method(get_active),
      method(getFingerprint, id),
      method(get_expiry_date, id),
      method(consume, id),
   );
   // clang-format on

}  // namespace SystemService
