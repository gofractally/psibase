#pragma once

#include <psibase/Actor.hpp>
#include <psibase/checker.hpp>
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
   /// The claim of the service's key `name`: the key, and the hash of the
   /// code that checks it, all 32 bytes (doc/consensus/claims-build.md,
   /// H.2). The hash is that of the code the key type's default checker
   /// account holds NOW (psibase/checker.hpp, checkerHash), read from the
   /// chain's state each time this is called: the vault gives a public key
   /// and signatures and no hash, and none is kept in the node's own data.
   /// It is what a transaction signed with the key names, and what
   /// `XKeys::askAs` is handed. Nothing, and why, where the vault gives no
   /// key or that account holds no code the chain runs as a checker.
   ///
   /// An account's auth service takes the claim only where it stored the
   /// key with this same hash: a key that was settled before the checker's
   /// account was given other code is set again at the auth service. What
   /// a person meets: after a checker's code is replaced, the node's own
   /// key is refused for `askAs` and for the transactions the node signs,
   /// until the account's key is set again; nothing says so before the
   /// first refusal.
   inline std::optional<psibase::Claim> claim(std::string_view name, std::string& why)
   {
      auto spki = NodeVault::spki(name, why);
      if (!spki)
         return {};
      const auto checker = psibase::requireVerifierFor(*spki);
      const auto hash    = psibase::checkerHash(checker);
      if (!hash)
      {
         why = "`" + checker.str() +
               "` holds no code on this chain: no claim is formed for its keys";
         return {};
      }
      return psibase::keyClaim(*hash, *spki);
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
