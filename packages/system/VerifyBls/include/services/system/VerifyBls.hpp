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
   /// the others out). `verifyPop` checks that proof. Whoever lets a key
   /// into a set that `verifyAgg` is used on checks it first, once: the
   /// `producers` service does, when a producer registers its finality key.
   ///
   /// Encodings, all of them the only form accepted:
   /// - A key (a claim's `rawData`): 48 bytes, the compressed point of G1 as
   ///   the Zcash serialization that the IETF scheme uses defines it. Not
   ///   the point at infinity; in the subgroup.
   /// - A signature or a proof of possession: 96 bytes, the compressed point
   ///   of G2. Not the point at infinity; in the subgroup.
   ///
   /// A method returns if what it was given is valid, and aborts if not.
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
      void verifySys(psibase::Checksum256 transactionHash,
                     psibase::Claim       claim,
                     std::vector<char>    proof);

      /// One signature of several keys: `proof` is the sum of the signatures
      /// that the holders of `keys` each made of the 32 bytes of `hash`.
      ///
      /// `keys` has at least one key. Each is checked as `verifySys` checks
      /// its key. A key listed twice counts twice: the caller lists each
      /// signer once.
      void verifyAgg(psibase::Checksum256           hash,
                     std::vector<std::vector<char>> keys,
                     std::vector<char>              proof);

      /// A proof of possession: `proof` is the signature, under
      /// `possessionTag`, of the 48 bytes of `key` by `key` itself.
      void verifyPop(std::vector<char> key, std::vector<char> proof);
   };
   PSIO_REFLECT(VerifyBls,
                method(verifySys, transactionHash, claim, proof),
                method(verifyAgg, hash, keys, proof),
                method(verifyPop, key, proof))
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
      std::vector<char> key;
      std::vector<char> proof;
      PSIO_REFLECT(VerifyPopArgs, key, proof)
   };
}  // namespace SystemService
