#pragma once

#include <psibase/check.hpp>
#include <psibase/crypto.hpp>
#include <psibase/secp256k1Callbacks.hpp>
#include <psibase/verifier.hpp>

#include <array>
#include <cstdint>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <vector>

extern "C"
{
#include <secp256k1.h>
}

// THE PROOF THAT COMES BACK WITH A PERSON'S KEYS for an account that is
// handed over to them (the producer's account): each of the two keys signs
// one value that names this chain, the account and the request, so that
// what x-admin puts the account under is keys somebody holds, made for
// this request and no other.
//
//   digest = SHA-256( "psibase handover v1" || 0x00 || chain id (32 bytes)
//                     || u8(len(account)) || account
//                     || u8(len(state))   || state )
//
// A proof is the secp256k1 ECDSA signature of that digest (not hashed
// again): r || s, 64 bytes, as 128 lower-case hex digits, with s in the
// lower half of the order. A key is the DER SubjectPublicKeyInfo of a
// secp256k1 key with a compressed point, in lower-case hex. Nothing else
// is taken: no other curve, no uncompressed point, no other length, no
// upper-case digit, no high s.
//
// The verification is verify-k1's (packages/system/VerifyK1), on
// libsecp256k1, linked in. The signing half is the Vault page's
// (packages/user/Vault/ui/src/passkey/handover-proof.ts).
namespace LocalService::HandoverProof
{
   using Bytes = std::span<const unsigned char>;

   inline constexpr std::string_view domain = "psibase handover v1";

   /// What both keys sign
   inline psibase::Checksum256 digest(const psibase::Checksum256& chainId,
                                      std::string_view            account,
                                      std::string_view            state)
   {
      psibase::check(account.size() <= 255 && state.size() <= 255,
                     "an account's name and a request's value are at most 255 bytes");
      std::vector<char> preimage;
      preimage.insert(preimage.end(), domain.begin(), domain.end());
      preimage.push_back(0);
      preimage.insert(preimage.end(), chainId.begin(), chainId.end());
      preimage.push_back(static_cast<char>(account.size()));
      preimage.insert(preimage.end(), account.begin(), account.end());
      preimage.push_back(static_cast<char>(state.size()));
      preimage.insert(preimage.end(), state.begin(), state.end());
      return psibase::sha256(preimage.data(), preimage.size());
   }

   /// The bytes that lower-case hex digits say; nothing for anything else
   inline std::optional<std::vector<unsigned char>> fromLowerHex(std::string_view text)
   {
      if (text.size() % 2)
         return {};
      auto digit = [](char c) -> int
      {
         if (c >= '0' && c <= '9')
            return c - '0';
         if (c >= 'a' && c <= 'f')
            return c - 'a' + 10;
         return -1;
      };
      std::vector<unsigned char> out;
      out.reserve(text.size() / 2);
      for (std::size_t i = 0; i < text.size(); i += 2)
      {
         int high = digit(text[i]), low = digit(text[i + 1]);
         if (high < 0 || low < 0)
            return {};
         out.push_back(static_cast<unsigned char>(high << 4 | low));
      }
      return out;
   }

   /// Half of the order of secp256k1, rounded down: the largest s taken
   inline constexpr std::array<unsigned char, 32> halfOrder{
       0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
       0xff, 0xff, 0xff, 0xff, 0xff, 0x5d, 0x57, 0x6e, 0x73, 0x57, 0xa4,
       0x50, 0x1d, 0xdf, 0xe9, 0x2f, 0x46, 0x68, 0x1b, 0x20, 0xa0};

   /// Whether the s of r || s is in the lower half of the order. (Nothing
   /// here is secret: a signature is public.)
   inline bool lowS(std::span<const unsigned char, 64> signature)
   {
      for (std::size_t i = 0; i < 32; ++i)
      {
         if (signature[32 + i] != halfOrder[i])
            return signature[32 + i] < halfOrder[i];
      }
      return true;
   }

   /// The compressed point of a key this path takes; empty for any other
   /// key (another curve, an uncompressed point, anything that is not the
   /// one encoding).
   inline Bytes compressedPoint(Bytes spki)
   {
      auto point = psibase::verifier::ecPoint(spki, psibase::KeyType::secp256k1);
      if (point.size() != 33 || (point[0] != 0x02 && point[0] != 0x03))
         return {};
      return point;
   }

   /// Why `proof` (128 lower-case hex digits) is not `spki`'s signature of
   /// `digest`, in words that can be shown; nothing if it is.
   inline std::optional<std::string> refusal(Bytes                       spki,
                                             const psibase::Checksum256& digest,
                                             std::string_view            proof)
   {
      auto point = compressedPoint(spki);
      if (point.empty())
         return "the key is not one this hand-over takes";
      if (proof.size() != 128)
         return "the proof is not a signature of the right length";
      auto bytes = fromLowerHex(proof);
      if (!bytes)
         return "the proof is not written as a signature is";
      std::span<const unsigned char, 64> signature{bytes->data(), 64};
      if (!lowS(signature))
         return "the proof is a signature in a form that is not taken";
      const secp256k1_context* ctx = secp256k1_context_static;
      secp256k1_pubkey         key;
      if (!secp256k1_ec_pubkey_parse(ctx, &key, point.data(), point.size()))
         return "the key is not one this hand-over takes";
      secp256k1_ecdsa_signature parsed;
      if (!secp256k1_ecdsa_signature_parse_compact(ctx, &parsed, signature.data()))
         return "the proof is not a signature";
      if (!secp256k1_ecdsa_verify(ctx, &parsed, digest.data(), &key))
         return "the proof does not show that the key is held";
      return {};
   }
}  // namespace LocalService::HandoverProof
