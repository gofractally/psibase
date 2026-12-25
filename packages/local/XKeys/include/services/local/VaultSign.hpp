#pragma once

#include <psibase/Actor.hpp>
#include <psibase/verifier.hpp>
#include <services/local/NodeVault.hpp>
#include <services/system/Transact.hpp>

// A node-local service signs as a chain account with a key of its own in
// the node's vault (rust/node/psinode/VAULT.md, section 7). The private
// half never leaves the vault: the service is given the public key and
// signatures. A vault that is locked or not made, on any node, is "nothing,
// and why": the service tells its own caller that it cannot act now.
namespace LocalService::VaultSign
{
   /// The claim of the service's key `name`: what a transaction names for
   /// it, and what the account's auth service is set to.
   inline std::optional<psibase::Claim> claim(std::string_view name, std::string& why)
   {
      auto spki = NodeVault::spki(name, why);
      if (!spki)
         return {};
      return psibase::Claim{.service = psibase::requireVerifierFor(*spki), .rawData = *spki};
   }

   /// A transaction of `actions`, signed by the service's key `name`.
   ///
   /// It is not sequenced (gofractally/psibase#2512): it names the head
   /// block and expires `seconds` after the HEAD BLOCK's time (the chain's
   /// time, never this computer's clock), 1 to
   /// `SystemService::hashSignAhead`. Sign just before it is sent.
   inline std::optional<psibase::SignedTransaction> transaction(std::string_view name,
                                                                std::vector<psibase::Action> actions,
                                                                std::uint32_t                seconds,
                                                                std::string&                 why)
   {
      using namespace psibase;
      using namespace SystemService;
      check(seconds >= 1 && seconds <= hashSignAhead.count(),
            "transaction lifetime must be 1 to " + std::to_string(hashSignAhead.count()) +
                " seconds after the head block's time");
      auto key = claim(name, why);
      if (!key)
         return {};
      // The head, read once: the block the transaction names, the time
      // its expiration is counted from, and the pair its budget (one
      // check of a signature) is counted in.
      auto                head   = to<Transact>().headBlock();
      const auto          naming = to<Transact>().signingHead();
      const std::uint64_t need[] = {claim_gas::signatureCheck};
      const auto          budget = claim_gas::budget(naming.pair(), need);
      if (!budget)
      {
         why = "the chain's limit for proofs does not cover one signature";
         return {};
      }
      Transaction trx{.tapos   = {.expiration    = hashExpiration(head.time, Seconds{seconds}),
                                  .refBlockIndex = naming.refBlockIndex,
                                  .claimBudget   = *budget},
                      .actions = std::move(actions),
                      .claims  = {std::move(*key)}};
      SignedTransaction signedTrx{.transaction{trx}};
      // What the key signs: the hash over the transaction's id and the
      // whole id of the block it names (psibase/claims.hpp, signedHash)
      auto hash = naming.signedHash(
          sha256(signedTrx.transaction.data(), signedTrx.transaction.size()));
      auto proof = NodeVault::sign(
          name, std::span<const char>{reinterpret_cast<const char*>(hash.data()), hash.size()}, why);
      if (!proof)
         return {};
      signedTrx.proofs.push_back(std::move(*proof));
      return signedTrx;
   }
}  // namespace LocalService::VaultSign
