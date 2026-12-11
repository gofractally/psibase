#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/block.hpp>
#include <psio/reflect.hpp>

#include <optional>
#include <span>
#include <string_view>
#include <utility>
#include <vector>

// POST /native/admin/keys/prove: the proof that this node holds the key of
// a claim, for the account that registers the key as a candidate
// (psibase/candidateKey.hpp; doc/consensus/vectors/candidate-key.json).
// The twin of prove_candidate_key and of the prove_key endpoint in
// rust/node/psinode/src/producer.rs.

namespace psibase
{
   struct Prover;

   /// The body of `POST /native/admin/keys/prove`
   struct ProveKeyRequest
   {
      AccountNumber account;
      Claim         claim;
   };
   PSIO_REFLECT(ProveKeyRequest, account, claim)

   /// Its reply
   struct ProveKeyReply
   {
      AccountNumber     account;
      Claim             claim;
      Checksum256       digest;
      std::vector<char> proof;
   };
   PSIO_REFLECT(ProveKeyReply, account, claim, digest, proof)

   /// What a node answers that is asked to prove a key it does not hold
   inline constexpr std::string_view noKeyForClaim = "this node holds no key for that claim";

   /// The proof that `prover` holds the key of `claim`, for `account`: the
   /// signature, by that key, of `candidateKeyDigest(account, claim)`, made
   /// as the node signs anything for the claim's verify service, so that
   /// the service takes the digest, the claim and the proof. The digest is
   /// made here from the account and the claim; nothing the caller hashed
   /// is signed. Nothing: the prover does not hold the key (a prover that
   /// does not gives no proof). Throws what the prover throws.
   std::optional<std::pair<Checksum256, std::vector<char>>> proveCandidateKey(const Prover& prover,
                                                                              AccountNumber account,
                                                                              const Claim&  claim);

   /// What the endpoint answers to a body
   struct ProveKeyAnswer
   {
      /// 200: `body` is the JSON of a ProveKeyReply. 400 (the body is not
      /// a request; one whose account has no name is none), 404 (no key:
      /// `noKeyForClaim`), 500 (the prover failed): `body` is the reason,
      /// as text.
      unsigned          status;
      std::vector<char> body;
   };
   ProveKeyAnswer answerProveKey(const Prover& prover, std::span<const char> json);
}  // namespace psibase
