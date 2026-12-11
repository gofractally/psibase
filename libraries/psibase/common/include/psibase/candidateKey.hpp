#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/block.hpp>
#include <psibase/crypto.hpp>

#include <string_view>
#include <vector>

// The proof that a node holds a block key, for the account that registers
// the key as a candidate (the Producers service's regCandidate; the node's
// POST /native/admin/keys/prove). doc/consensus/vectors/candidate-key.json
// has the bytes of an example. The twin of candidate_key_preimage and
// candidate_key_digest in rust/psibase/src/block.rs.

namespace psibase
{
   /// What begins the bytes a node signs to show that it holds the key of
   /// a claim. ASCII, no terminator.
   inline constexpr std::string_view candidateKeyTag = "psibase:candidate-key:v1";

   /// The bytes whose SHA-256 is `candidateKeyDigest`: the tag, the
   /// account as 8 bytes, least significant first, and the PSSZ of the
   /// claim.
   inline std::vector<char> candidateKeyPreimage(AccountNumber account, const Claim& claim)
   {
      std::vector<char> bytes(candidateKeyTag.begin(), candidateKeyTag.end());
      for (int i = 0; i < 8; ++i)
         bytes.push_back(static_cast<char>(account.value >> (8 * i)));
      auto packed = psio::to_pssz(claim);
      bytes.insert(bytes.end(), packed.begin(), packed.end());
      return bytes;
   }

   /// The digest a proof of possession of a block key is a signature of:
   /// what the claim's verify service is given as the hash, with the claim
   /// and the proof.
   inline Checksum256 candidateKeyDigest(AccountNumber account, const Claim& claim)
   {
      auto bytes = candidateKeyPreimage(account, claim);
      return sha256(bytes.data(), bytes.size());
   }
}  // namespace psibase
