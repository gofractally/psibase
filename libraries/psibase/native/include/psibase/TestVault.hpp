#pragma once

// The vault of a C++ test node (`psinode --insecure-test-mode`) and of the
// C++ tester: what the host function `vault` asks while this node has no
// vault of its own.
//
// It stands in for the Rust node's vault (rust/node/psinode-vault) in the
// one state a test node's vault is in: unlocked for development, by nobody's
// passkey. It answers every method with that vault's replies and sentences,
// and makes every key, MAC and signature by that vault's derivations (the
// vectors of its tests are held in TestVaultTests.cpp), so that a service
// sees no difference.
//
// What it is NOT:
//  - It keeps nothing secret. Its master key is made from a value every
//    build has; the arithmetic is not constant-time. It must never be given
//    to a node that is not a test node: who constructs one decides that
//    (psinode: only after the refusals of psibase/testMode.hpp).
//  - NO FILE STAYS. Keys' epochs, secrets and grants are in memory: a node
//    that is started again has the same keys at epoch 0 (the master key is
//    the same) and no secret. The Rust node's test vault keeps a file.
//  - It has no passkeys: `unlock` is refused, a vault that was locked stays
//    locked until the node is started again, and keys are neither taken in
//    nor given out (`import`, `export`).

#include <psibase/Prover.hpp>
#include <psibase/vault.hpp>

#include <array>
#include <chrono>
#include <cstdint>
#include <map>
#include <memory>
#include <mutex>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <vector>

namespace psibase
{
   namespace test_vault
   {
      using Bytes32 = std::array<unsigned char, 32>;

      // What a test node's vault is made from (psinode-vault,
      // INSECURE_TEST_SECRET): 30 characters and two zero bytes.
      inline constexpr std::string_view insecureTestSecret{"psinode insecure test mode v1.\0\0",
                                                           32};

      // HKDF-SHA256 (RFC 5869)
      void    hkdf(std::span<const unsigned char> ikm,
                   std::span<const unsigned char> salt,
                   std::span<const unsigned char> info,
                   std::span<unsigned char>       out);
      Bytes32 hmac(std::span<const unsigned char> key, std::span<const unsigned char> data);

      // A P-256 private key from `ikm`: HKDF with `info` and one more byte,
      // a counter from 0, until the 32 bytes are a scalar of the curve
      // (psinode-vault, derive_key).
      Bytes32 deriveKey(std::span<const unsigned char> ikm, std::string_view info);
      // Its public key as DER (SubjectPublicKeyInfo, 91 bytes)
      std::vector<char> spkiOf(const Bytes32& key);
      // r and s of a SHA-256 digest, s in the lower half, deterministic
      // (RFC 6979)
      std::vector<char> signDigest(const Bytes32& key, std::span<const unsigned char> digest);

      // A name in the vault: `<owner>.<name>`, lower-case letters, digits,
      // `-` and `.`, at most 64 characters
      bool validLabel(std::string_view label);
   }  // namespace test_vault

   class TestVault
   {
     public:
      // The master key: HKDF-SHA256(secret, info = "psibase C++ node
      // development vault master v1"). (The Rust node's is random for each
      // vault file; there is no file here to keep one in.)
      explicit TestVault(std::string_view secret = test_vault::insecureTestSecret);
      // A vault that nobody has made yet (a tester's chain before
      // `testerVault(chain, 1)`): `made()` is false until
      // `unlockForDevelopment`, and it is not to be asked before. Its master
      // key is 32 random bytes, drawn here: every such vault has keys of
      // its own, as every vault file of the Rust tester has (psitest-rs,
      // chain.rs), and no secret that is written down makes them.
      struct NotMade
      {
      };
      explicit TestVault(NotMade);
      ~TestVault();

      bool made() const { return _made; }
      // The tester's `testerVault`: 1 makes the vault the first time and
      // unlocks it (psinode-vault, unlock_for_development), 2 locks it
      // (lock: every grant goes; keys and secrets are what they were at
      // the next unlock)
      void unlockForDevelopment();
      void lock();

      // The host function: `caller` (a node-local service's account) asks.
      // A service names what is its own: `<caller>.` is put before `name`.
      // `admin` (the caller is x-admin): the admin methods too, with whole
      // labels. Never throws for what is asked: the reply says why not.
      VaultReply handle(std::string_view caller, bool admin, const VaultRequest& request);

      bool unlocked() const { return _unlocked; }

      // A secret set with no admin (the tester's `testerVaultSecret`). An
      // empty value takes the secret away. Nothing: done; else why not.
      std::optional<std::string> setSecretForDevelopment(std::string_view      label,
                                                         std::span<const char> value);

      // For a test of a grant's life: every grant is `by` older
      void ageGrants(std::chrono::seconds by);

     private:
      struct KeyEntry
      {
         std::uint32_t epoch    = 0;
         bool          prepared = false;
      };
      struct Grant
      {
         std::string                           label;
         std::string                           purpose;
         test_vault::Bytes32                   binding;
         std::chrono::steady_clock::time_point made;
      };
      struct Refusal
      {
         std::string text;
      };

      VaultReply          step(std::string_view caller, bool admin, const VaultRequest& request);
      void                needUnlocked() const;
      void                ensureKey(const std::string& label);
      const KeyEntry&     entry(const std::string& label) const;
      std::uint32_t       epochFor(const std::string& label, std::optional<std::uint32_t> e) const;
      test_vault::Bytes32 derived(const std::string& label, std::uint32_t epoch) const;
      std::vector<char>   spki(const std::string& label, std::optional<std::uint32_t> epoch) const;
      std::vector<char>   sign(const std::string&           label,
                               std::optional<std::uint32_t> epoch,
                               std::span<const char>        digest) const;
      void                putSecret(const std::string& label, std::span<const char> value);
      std::string         state() const;

      test_vault::Bytes32                      _master;
      bool                                     _made     = true;
      bool                                     _unlocked = true;
      std::map<std::string, KeyEntry>          _keys;
      std::map<std::string, std::vector<char>> _secrets;
      std::vector<Grant>                       _grants;
   };

   // One test vault for the node, asked from every thread that runs a
   // node-local service and from the thread that signs blocks.
   class SharedTestVault
   {
     public:
      explicit SharedTestVault(std::string_view secret = test_vault::insecureTestSecret)
          : _vault(secret)
      {
      }
      explicit SharedTestVault(TestVault::NotMade notMade) : _vault(notMade) {}
      bool made()
      {
         std::lock_guard lock{_mutex};
         return _vault.made();
      }
      void unlockForDevelopment()
      {
         std::lock_guard lock{_mutex};
         _vault.unlockForDevelopment();
      }
      void lock()
      {
         std::lock_guard lock{_mutex};
         _vault.lock();
      }
      VaultReply handle(std::string_view caller, bool admin, const VaultRequest& request)
      {
         std::lock_guard lock{_mutex};
         return _vault.handle(caller, admin, request);
      }
      std::optional<std::string> setSecretForDevelopment(std::string_view      label,
                                                         std::span<const char> value)
      {
         std::lock_guard lock{_mutex};
         return _vault.setSecretForDevelopment(label, value);
      }

     private:
      std::mutex _mutex;
      TestVault  _vault;
   };

   // The vault's key `node.block-signing` as a key of the node: it signs a
   // block whose producer's claim is that key, while the vault is unlocked
   // (the Rust node's psinode-prover, VaultProver). The signature is of the
   // SHA-256 of the data: r and s, s in the lower half.
   struct TestVaultProver : Prover
   {
      explicit TestVaultProver(std::shared_ptr<SharedTestVault> vault) : vault(std::move(vault)) {}
      std::vector<char> prove(std::span<const char> data, const Claim& claim) const override;
      // (never removed: it is the node's own)
      bool remove(const Claim&) override { return false; }
      void get(std::vector<HeldKey>&) const override;
      void get(std::vector<ClaimKey>&) const override {}
      // The key's public half as DER; nothing while the vault is locked
      std::vector<char>                publicKey() const;
      std::shared_ptr<SharedTestVault> vault;
   };
}  // namespace psibase
