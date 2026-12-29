#pragma once

#include <psibase/AccountNumber.hpp>
#include <psio/reflect.hpp>

#include <memory>
#include <span>
#include <vector>

namespace psibase
{
   struct Claim;
   struct ClaimKey;

   // A PROVER NAMES ITS KEY AND NO CODE (doc/consensus/claims-build.md,
   // 5.5). A claim names the code that checks it by that code's hash, and a
   // hash is a chain's: a prover has no chain and cannot know one. So what
   // a prover lists is keys (HeldKey), it forms no claim, and it answers
   // for a claim whose rawData is its key whatever code the claim names
   // (answersFor). A claim is formed where a chain is at hand. The Rust
   // node's psinode-prover (src/prover.rs).

   // A key a prover holds, as the prover lists it: the public half.
   //
   // `service` names THE KEY'S TYPE AND NO CODE, as it does in a key at
   // rest (ClaimKey): the word is the account name the type's standard
   // checker has. `rawData` is the public key, a DER SubjectPublicKeyInfo:
   // what a claim for this key has as its rawData.
   //
   // It is a key and no claim, and nothing may hand it on as one: whoever
   // forms a claim for it reads the hash of the checker's code on the
   // chain the claim is for. These are the bytes the node's call for its
   // keys answers (/native/admin/keys).
   struct HeldKey
   {
      AccountNumber     service;
      std::vector<char> rawData;
      friend bool       operator==(const HeldKey&, const HeldKey&) = default;
      PSIO_REFLECT(HeldKey, service, rawData)
   };

   // Whether a prover that holds publicKey signs for this claim: the
   // claim's rawData is the key, WHATEVER CODE THE CLAIM NAMES. The claim
   // is the chain's record of the producer, taken with a proof made by the
   // same key, and the key signs the same bytes under any checker.
   //
   // Not for a claim that names no code: such a claim has the empty proof
   // and no other (header-v2.md, L4), so a signature would lose the block.
   bool answersFor(std::span<const char> publicKey, const Claim& claim);

   struct Prover
   {
      virtual std::vector<char> prove(std::span<const char> data, const Claim&) const = 0;
      // Returns true if the Prover should be removed from its parent
      virtual bool remove(const Claim&) = 0;
      // Appends the keys this prover holds, each by its public half
      virtual void get(std::vector<HeldKey>&) const = 0;
      // Appends the keys that are stored in the node's config file: the
      // key's type and the private key. Keys held by a device are not
      // included.
      virtual void get(std::vector<ClaimKey>&) const = 0;
   };

   /// Returns the result from the first Prover that returns a valid signature
   struct CompoundProver : Prover
   {
      std::vector<char> prove(std::span<const char> data, const Claim& claim) const;
      bool              remove(const Claim&);
      void              remove(const std::shared_ptr<Prover>&);
      void              add(std::shared_ptr<Prover>);
      void                                 get(std::vector<HeldKey>&) const;
      void              get(std::vector<ClaimKey>&) const;
      std::vector<std::shared_ptr<Prover>> provers;
   };

   struct FixedProver : Prover
   {
      explicit FixedProver(const std::vector<char>& proof);
      std::vector<char>        prove(std::span<const char> data, const Claim& claim) const;
      bool                     remove(const Claim&);
      void                     get(std::vector<HeldKey>&) const;
      void                     get(std::vector<ClaimKey>&) const;
      const std::vector<char>& proof;
   };

   /// Throws if it cannot produce a valid signature, unless the claim names
   /// no code: such a claim needs none.
   struct CheckedProver : Prover
   {
      CheckedProver(std::shared_ptr<Prover> next) : next(std::move(next)) {}
      std::vector<char>       prove(std::span<const char> data, const Claim& claim) const;
      bool                    remove(const Claim&);
      void                    get(std::vector<HeldKey>&) const;
      void                    get(std::vector<ClaimKey>&) const;
      std::shared_ptr<Prover> next;
   };

}  // namespace psibase
