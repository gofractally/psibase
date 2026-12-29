#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/Prover.hpp>
#include <psibase/wif.hpp>

namespace psibase
{
   struct PrivateKey;
   struct OpenSSLProver : Prover
   {
     public:
      // Creates a new key of the type that service names
      // (psibase/verifier.hpp). Throws if service names no known type.
      OpenSSLProver(AccountNumber service);
      // Loads a private key. Throws unless service names its type.
      OpenSSLProver(AccountNumber service, std::span<const char> key);
      // A secp256k1 key read from WIF (psibase/wif.hpp), of the type named
      // verify-k1. Its public key has the form the string asks for: the
      // compressed point, or the uncompressed one for the older 5...
      // strings.
      explicit OpenSSLProver(const WifKey& key);
      ~OpenSSLProver();
      std::vector<char> prove(std::span<const char> data, const Claim& claim) const;
      bool              remove(const Claim&);
      void              get(std::vector<HeldKey>&) const;
      void              get(std::vector<ClaimKey>&) const;
      // This prover's key: its type and its public half. A key and no
      // claim.
      HeldKey key() const;

     private:
      AccountNumber     service;
      std::vector<char> pubKey;
      void*             privateKey;
   };
}  // namespace psibase
