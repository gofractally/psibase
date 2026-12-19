#pragma once

// The page's half of the node's vault, for x-admin's test: the box an
// admin passkey's unlock secret travels in (rust/node/psinode/VAULT.md,
// section 2; the page's own is ui/src/lib/vault-box.ts). A box is the
// sender's fresh P-256 point (65 bytes), a nonce (12) and AES-256-GCM of
// the plaintext with the context as associated data, under
// HKDF-SHA256(ECDH x, salt = context, info = purpose || sender's point ||
// recipient's point).
//
// The wasm build of Botan has the curve and no AES, so AES-256-GCM is
// written out here. It is held to the vector the node's crate and the
// page are held to (XAdmin-test.cpp), and to nothing else: test code.

#include <botan/auto_rng.h>
#include <botan/entropy_src.h>
// Botan's internal headers include public ones that announce, with a
// #pragma message, that they will be internal one day. Nothing to act on
// here: these two headers are the internal interface this file is written on.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-W#pragma-messages"
#include <botan/internal/pcurves.h>
#include <botan/internal/pcurves_instance.h>
#pragma clang diagnostic pop
#include <psibase/crypto.hpp>

#include <array>
#include <cstring>
#include <memory>
#include <span>
#include <string>
#include <string_view>
#include <vector>

namespace vaultbox
{
   using Bytes = std::vector<unsigned char>;

   inline Bytes bytes(std::string_view text)
   {
      return {text.begin(), text.end()};
   }

   inline Bytes join(std::initializer_list<std::span<const unsigned char>> parts)
   {
      Bytes out;
      for (auto part : parts)
         out.insert(out.end(), part.begin(), part.end());
      return out;
   }

   inline std::array<unsigned char, 32> hmac(std::span<const unsigned char> key,
                                             std::span<const unsigned char> data)
   {
      auto mac = psibase::hmacSha256(
          std::span<const char>{reinterpret_cast<const char*>(key.data()), key.size()},
          std::span<const char>{reinterpret_cast<const char*>(data.data()), data.size()});
      std::array<unsigned char, 32> out;
      std::memcpy(out.data(), mac.data(), 32);
      return out;
   }

   /// HKDF-SHA256 (RFC 5869), 32 bytes
   inline std::array<unsigned char, 32> hkdf32(std::span<const unsigned char> ikm,
                                               std::span<const unsigned char> salt,
                                               std::span<const unsigned char> info)
   {
      auto              prk = hmac(salt, ikm);
      Bytes             block{info.begin(), info.end()};
      block.push_back(1);
      return hmac(prk, block);
   }

   /// The vault's `derive_key`: the first counter gives a scalar (but for
   /// one input in 2^32)
   inline std::array<unsigned char, 32> deriveKey(std::span<const unsigned char> ikm,
                                                  std::string_view               info)
   {
      auto full = bytes(info);
      full.push_back(0);
      return hkdf32(ikm, {}, full);
   }

   /// The page's unlock secret from a passkey's PRF output
   inline std::array<unsigned char, 32> unlockSecret(std::span<const unsigned char> prf)
   {
      return hkdf32(prf, {}, bytes("psibase node vault unlock v1"));
   }

   struct Aes256
   {
      unsigned char sbox[256];
      unsigned char roundKey[15][16];

      static unsigned char xtime(unsigned char x)
      {
         return static_cast<unsigned char>((x << 1) ^ ((x & 0x80) ? 0x1b : 0));
      }
      static unsigned char mul(unsigned char a, unsigned char b)
      {
         unsigned char r = 0;
         while (b)
         {
            if (b & 1)
               r ^= a;
            a = xtime(a);
            b >>= 1;
         }
         return r;
      }

      explicit Aes256(std::span<const unsigned char, 32> key)
      {
         for (int i = 0; i < 256; ++i)
         {
            unsigned char inverse = 0;
            for (int j = 1; i && j < 256; ++j)
               if (mul(static_cast<unsigned char>(i), static_cast<unsigned char>(j)) == 1)
               {
                  inverse = static_cast<unsigned char>(j);
                  break;
               }
            unsigned char s = inverse, x = inverse;
            for (int k = 0; k < 4; ++k)
            {
               x = static_cast<unsigned char>((x << 1) | (x >> 7));
               s ^= x;
            }
            sbox[i] = s ^ 0x63;
         }
         unsigned char w[60][4];
         std::memcpy(w, key.data(), 32);
         unsigned char rcon = 1;
         for (int i = 8; i < 60; ++i)
         {
            unsigned char t[4];
            std::memcpy(t, w[i - 1], 4);
            if (i % 8 == 0)
            {
               unsigned char first = t[0];
               t[0]                = sbox[t[1]] ^ rcon;
               t[1]                = sbox[t[2]];
               t[2]                = sbox[t[3]];
               t[3]                = sbox[first];
               rcon                = xtime(rcon);
            }
            else if (i % 8 == 4)
               for (auto& b : t)
                  b = sbox[b];
            for (int k = 0; k < 4; ++k)
               w[i][k] = w[i - 8][k] ^ t[k];
         }
         std::memcpy(roundKey, w, 240);
      }

      void encrypt(unsigned char b[16]) const
      {
         auto add = [&](int round)
         {
            for (int i = 0; i < 16; ++i)
               b[i] ^= roundKey[round][i];
         };
         add(0);
         for (int round = 1; round <= 14; ++round)
         {
            unsigned char t[16];
            for (int c = 0; c < 4; ++c)
               for (int row = 0; row < 4; ++row)
                  t[4 * c + row] = sbox[b[4 * ((c + row) % 4) + row]];
            if (round < 14)
               for (int c = 0; c < 4; ++c)
               {
                  unsigned char* a  = t + 4 * c;
                  unsigned char  a0 = a[0], a1 = a[1], a2 = a[2], a3 = a[3];
                  a[0] = mul(a0, 2) ^ mul(a1, 3) ^ a2 ^ a3;
                  a[1] = a0 ^ mul(a1, 2) ^ mul(a2, 3) ^ a3;
                  a[2] = a0 ^ a1 ^ mul(a2, 2) ^ mul(a3, 3);
                  a[3] = mul(a0, 3) ^ a1 ^ a2 ^ mul(a3, 2);
               }
            std::memcpy(b, t, 16);
            add(round);
         }
      }
   };

   /// AES-256-GCM with a 12-byte nonce: the ciphertext and its 16-byte tag
   inline Bytes gcm(std::span<const unsigned char, 32> key,
                    std::span<const unsigned char, 12> nonce,
                    std::span<const unsigned char>     aad,
                    std::span<const unsigned char>     plaintext)
   {
      Aes256        aes{key};
      unsigned char h[16] = {};
      aes.encrypt(h);
      unsigned char y[16] = {};
      auto          absorb = [&](std::span<const unsigned char> data)
      {
         for (std::size_t at = 0; at < data.size(); at += 16)
         {
            for (std::size_t i = 0; i < 16 && at + i < data.size(); ++i)
               y[i] ^= data[at + i];
            unsigned char z[16] = {}, v[16];
            std::memcpy(v, h, 16);
            for (int i = 0; i < 128; ++i)
            {
               if (y[i / 8] & (0x80 >> (i % 8)))
                  for (int k = 0; k < 16; ++k)
                     z[k] ^= v[k];
               bool low = v[15] & 1;
               for (int k = 15; k > 0; --k)
                  v[k] = static_cast<unsigned char>((v[k] >> 1) | (v[k - 1] << 7));
               v[0] >>= 1;
               if (low)
                  v[0] ^= 0xe1;
            }
            std::memcpy(y, z, 16);
         }
      };
      unsigned char counter[16] = {};
      std::memcpy(counter, nonce.data(), 12);
      Bytes out(plaintext.begin(), plaintext.end());
      for (std::size_t at = 0, n = 2; at < out.size(); at += 16, ++n)
      {
         counter[12] = static_cast<unsigned char>(n >> 24);
         counter[13] = static_cast<unsigned char>(n >> 16);
         counter[14] = static_cast<unsigned char>(n >> 8);
         counter[15] = static_cast<unsigned char>(n);
         unsigned char stream[16];
         std::memcpy(stream, counter, 16);
         aes.encrypt(stream);
         for (std::size_t i = 0; i < 16 && at + i < out.size(); ++i)
            out[at + i] ^= stream[i];
      }
      absorb(aad);
      absorb(out);
      unsigned char lengths[16] = {};
      std::uint64_t aadBits = aad.size() * 8, textBits = out.size() * 8;
      for (int i = 0; i < 8; ++i)
      {
         lengths[7 - i]  = static_cast<unsigned char>(aadBits >> (8 * i));
         lengths[15 - i] = static_cast<unsigned char>(textBits >> (8 * i));
      }
      absorb(lengths);
      counter[12] = counter[13] = counter[14] = 0;
      counter[15]                             = 1;
      aes.encrypt(counter);
      for (int i = 0; i < 16; ++i)
         out.push_back(counter[i] ^ y[i]);
      return out;
   }

   struct P256
   {
      std::shared_ptr<const Botan::PCurve::PrimeOrderCurve> curve =
          Botan::PCurve::PCurveInstance::secp256r1();
      Botan::Entropy_Sources                 sources;
      std::unique_ptr<Botan::AutoSeeded_RNG> rng;

      P256()
      {
         sources.add_source(Botan::Entropy_Source::create("getentropy"));
         rng = std::make_unique<Botan::AutoSeeded_RNG>(sources);
      }

      /// The uncompressed point of a private key
      Bytes publicOf(std::span<const unsigned char, 32> scalar)
      {
         auto  k = curve->deserialize_scalar(scalar);
         Bytes out(65);
         curve->serialize_point(out, curve->point_to_affine(curve->mul_by_g(k.value(), *rng)));
         return out;
      }

      /// The x coordinate of scalar * point
      Bytes shared(std::span<const unsigned char, 32> scalar, std::span<const unsigned char> point)
      {
         auto k  = curve->deserialize_scalar(scalar);
         auto pt = curve->deserialize_point_uncompressed(point);
         auto x  = curve->mul_x_only(pt.value(), k.value(), *rng);
         return {x.begin(), x.end()};
      }
   };

   /// The vault's `seal_box_with`
   inline Bytes sealBox(P256&                              curve,
                        std::span<const unsigned char, 32> sender,
                        std::span<const unsigned char, 12> nonce,
                        std::span<const unsigned char>     recipient,
                        std::span<const unsigned char>     context,
                        std::string_view                   purpose,
                        std::span<const unsigned char>     plaintext)
   {
      auto from   = curve.publicOf(sender);
      auto shared = curve.shared(sender, recipient);
      auto key    = hkdf32(shared, context, join({bytes(purpose), from, recipient}));
      auto sealed = gcm(key, nonce, context, plaintext);
      return join({from, nonce, sealed});
   }

   /// An unlock secret in a box to a challenge of the vault's, as the page
   /// sends it: a sender key and a nonce of the moment
   inline Bytes sealToChallenge(P256&                              curve,
                                std::span<const unsigned char, 32> secret,
                                std::span<const unsigned char>     nodePoint,
                                std::span<const unsigned char>     challengeNonce)
   {
      std::array<unsigned char, 32> seed;
      std::array<unsigned char, 12> nonce;
      curve.rng->randomize(seed);
      curve.rng->randomize(nonce);
      return sealBox(curve, deriveKey(seed, "a sender of the moment"), nonce, nodePoint,
                     challengeNonce, "psibase node vault unlock box v1", secret);
   }
}  // namespace vaultbox
