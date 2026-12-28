#pragma once

#include <psibase/Rpc.hpp>
#include <psibase/block.hpp>
#include <psibase/crypto.hpp>
#include <psibase/Service.hpp>
#include <psibase/nativeTables.hpp>

namespace LocalService
{
   /// THIS SERVICE HOLDS NO KEY. A node-local service's keys are in the
   /// node's vault (rust/node/psinode/VAULT.md), which each service asks
   /// for itself: the public key with `spki`, a signature with `sign`
   /// (services/local/VaultSign.hpp builds and signs a transaction with
   /// one). What is left here is the one thing that needs this service's
   /// privilege: asking a chain service something AS an account.
   struct XKeys : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"x-keys"};

      /// The digest a caller of `askAs` signs: the SHA-256 of a fixed tag
      /// and the packed action.
      static psibase::Checksum256 askDigest(const psibase::Action& action);

      /// Asks a service something AS AN ACCOUNT THE CALLER HOLDS THE KEY
      /// OF: calls `action` with `action.sender` as its sender, where the
      /// caller runs, and returns what the action returned (packed).
      ///
      /// For what a service tells an account about itself and nobody else
      /// (its balance, its fuel). The caller must be a service of this
      /// node. `claim` is the public key it holds in the node's vault and
      /// `proof` is that key's signature of `askDigest(action)`; the claim
      /// must authorize `action.sender` for the action, exactly as it
      /// would in a transaction: whoever may sign a transaction as the
      /// account may ask as it. The account's auth service is asked as a
      /// node's gateway asks it, with nobody signed in: an account that is
      /// left to its host (auth-any, with host data) is asked as by nobody
      /// here, whatever key the caller holds. Nothing is sent to the
      /// chain; a call made while answering a request changes no chain
      /// state.
      std::vector<char> askAs(psibase::Action action, psibase::Claim claim, std::vector<char> proof);
   };
   PSIO_REFLECT(XKeys, method(askAs, action, claim, proof))
   PSIBASE_REFLECT_TABLES(XKeys)

   inline psibase::Checksum256 XKeys::askDigest(const psibase::Action& action)
   {
      static constexpr std::string_view tag = "psibase x-keys askAs v1";
      std::vector<char>                 data{tag.begin(), tag.end()};
      auto                              packed = psio::to_pssz(action);
      data.insert(data.end(), packed.begin(), packed.end());
      return psibase::sha256(data.data(), data.size());
   }
}  // namespace LocalService
