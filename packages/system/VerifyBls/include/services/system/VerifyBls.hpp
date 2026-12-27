#pragma once

#include <psibase/Service.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/verifier.hpp>

#include <string_view>
#include <vector>

namespace SystemService
{
   /// Verifies BLS signatures on the curve BLS12-381, with public keys in G1
   /// (48 bytes) and signatures in G2 (96 bytes): the IETF scheme
   /// `BLS_SIG_BLS12381G2_XMD:SHA-256_SSWU_RO_POP_` (draft-irtf-cfrg-bls-signature,
   /// "proof of possession"; hashing to the curve as RFC 9380).
   ///
   /// Signatures of this scheme add up: the sum of several keys' signatures
   /// of one message is a signature of that message by the sum of the keys.
   /// `verifyAgg` checks such a sum, which is how a block's finality is
   /// proved by one signature (gofractally/psibase#2399).
   ///
   /// Adding keys up is only sound for keys whose holders have shown that
   /// they hold the private key (otherwise a key can be made up that cancels
   /// the others out). `verifyPop` checks that proof, which is made for one
   /// account. Whoever lets a key into a set that `verifyAgg` is used on
   /// checks it first, once: the `producers` service does, when a producer
   /// registers its finality key.
   ///
   /// Encodings, all of them the only form accepted:
   /// - A key (a claim's `rawData`): 48 bytes, the compressed point of G1 as
   ///   the Zcash serialization that the IETF scheme uses defines it. Not
   ///   the point at infinity; in the subgroup.
   /// - A signature or a proof of possession: 96 bytes, the compressed point
   ///   of G2. Not the point at infinity; in the subgroup.
   ///
   /// A method returns `true` if what it was given is valid, and aborts if not.
   struct VerifyBls : psibase::Service
   {
      static constexpr auto     service      = psibase::verifier::bls;
      static constexpr uint64_t serviceFlags = psibase::CodeRow::isVerify;

      static constexpr std::size_t keySize       = 48;
      static constexpr std::size_t signatureSize = 96;

      /// The domain separation tag of a signature
      static constexpr std::string_view signatureTag =
          "BLS_SIG_BLS12381G2_XMD:SHA-256_SSWU_RO_POP_";
      /// The domain separation tag of a proof of possession
      static constexpr std::string_view possessionTag =
          "BLS_POP_BLS12381G2_XMD:SHA-256_SSWU_RO_POP_";

      /// One signature of one key. The message signed is the 32 bytes of
      /// `transactionHash`.
      ///
      /// Answers `true` (the one byte 01) where the proof is the key's
      /// signature of the hash, and aborts with its reason otherwise: it
      /// never answers `false`. Whoever asks takes `true` and nothing else
      /// (doc/consensus/claims-build.md, 3.2 and 3.3).
      bool verifySys(psibase::Checksum256 transactionHash,
                     psibase::Claim       claim,
                     std::vector<char>    proof);

      /// One signature of several keys: `proof` is the sum of the signatures
      /// that the holders of `keys` each made of the 32 bytes of `hash`.
      ///
      /// `keys` has at least one key. Each is checked as `verifySys` checks
      /// its key. A key listed twice counts twice: the caller lists each
      /// signer once.
      ///
      /// Answers `true` where the proof is that sum, and aborts with its
      /// reason otherwise, as `verifySys` does.
      bool verifyAgg(psibase::Checksum256           hash,
                     std::vector<std::vector<char>> keys,
                     std::vector<char>              proof);

      /// A proof of possession, made for one account: `proof` is the
      /// signature, under `possessionTag`, by `key` itself, of 56 bytes: the
      /// account's number (8 bytes, least significant first, as an
      /// AccountNumber is packed) and then the 48 bytes of `key`.
      ///
      /// The account is part of what is signed so that the proof serves
      /// that account only: a proof is public once it has been used, and one
      /// over the key alone (the IETF scheme's own PopProve) could be
      /// presented by anybody, for any account.
      ///
      /// Answers `true` (the one byte 01) for such a proof and aborts
      /// otherwise, as `verifySys` does.
      bool verifyPop(psibase::AccountNumber account,
                     std::vector<char>      key,
                     std::vector<char>      proof);

      /// The bytes a proof of possession signs
      static std::vector<char> possessionMessage(psibase::AccountNumber  account,
                                                 const std::vector<char>& key)
      {
         std::vector<char> result(sizeof(account.value));
         for (std::size_t i = 0; i < sizeof(account.value); ++i)
            result[i] = static_cast<char>(account.value >> (8 * i));
         result.insert(result.end(), key.begin(), key.end());
         return result;
      }
   };
   PSIO_REFLECT(VerifyBls,
                method(verifySys, transactionHash, claim, proof),
                method(verifyAgg, hash, keys, proof),
                method(verifyPop, account, key, proof))
   PSIBASE_REFLECT_TABLES(VerifyBls)

   /// The arguments of `VerifyBls::verifyAgg`, as an action's data
   struct VerifyAggArgs
   {
      psibase::Checksum256           hash;
      std::vector<std::vector<char>> keys;
      std::vector<char>              proof;
      PSIO_REFLECT(VerifyAggArgs, hash, keys, proof)
   };

   /// The arguments of `VerifyBls::verifyPop`, as an action's data
   struct VerifyPopArgs
   {
      psibase::AccountNumber account;
      std::vector<char>      key;
      std::vector<char>      proof;
      PSIO_REFLECT(VerifyPopArgs, account, key, proof)
   };
}  // namespace SystemService
