#pragma once

#include <psibase/api.hpp>
#include <psibase/vault.hpp>

#include <span>

// What x-admin asks the node's vault, and what it is answered
// (rust/node/psinode/VAULT.md, sections 6 and 7; doc/consensus/host-api.md,
// section 17). The two shapes are psibase/vault.hpp's, which are the vault
// module's own (rust/psibase_vault); the test of x-admin holds them to
// bytes that crate produced.
namespace LocalService::NodeVault
{
   using Request = psibase::VaultRequest;
   using Reply   = psibase::VaultReply;

   /// Asks the node's vault. Subjective execution only, and only a
   /// node-local service may. A vault that is locked or not there, and a
   /// request it refuses, is `error` in the reply: the reason, in words
   /// that can be shown.
   inline Reply vaultCall(const Request& request)
   {
      auto packed = psio::to_pssz(request);
      auto size   = psibase::raw::vault(packed.data(), packed.size());
      auto reply  = psibase::getResult(size);
      return psio::from_pssz<Reply>(std::span<const char>{reply});
   }
}  // namespace LocalService::NodeVault
