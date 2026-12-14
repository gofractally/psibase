#pragma once

#include <psibase/api.hpp>
#include <psibase/vault.hpp>

#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <vector>

// What x-admin asks the node's vault, and what it is answered
// (rust/node/psinode/VAULT.md, sections 6 and 7; doc/consensus/host-api.md,
// section 17). The two shapes are psibase/vault.hpp's, which are the vault
// module's own (rust/psibase_vault); the test of x-admin holds them to
// bytes that crate produced.
namespace LocalService::NodeVault
{
   using Request = psibase::VaultRequest;
   using Reply   = psibase::VaultReply;

   /// Asks the node's vault. Subjective execution only, and only a
   /// node-local service may. A vault that is locked or not there, and a
   /// request it refuses, is `error` in the reply: the reason, in words
   /// that can be shown.
   inline Reply vaultCall(const Request& request)
   {
      auto packed = psio::to_pssz(request);
      auto size   = psibase::raw::vault(packed.data(), packed.size());
      auto reply  = psibase::getResult(size);
      return psio::from_pssz<Reply>(std::span<const char>{reply});
   }

   // WHAT A NODE-LOCAL SERVICE ASKS FOR ITS OWN NAMES (VAULT.md, section
   // 7). `name` is the part after the service's account: the node puts
   // `<caller>.` before it, so a service reaches only what is its own.
   // Each answer is the vault's, or nothing and the vault's reason in
   // `why` (locked, no vault yet, nothing under this name): the service
   // says that to its own caller in words. Nothing here aborts.

   /// Whether the vault is unlocked. False on a node that has none.
   inline bool unlocked()
   {
      return vaultCall({.method = "unlocked"}).flag;
   }

   /// The public key of the service's key `name` that signs now, as a DER
   /// SubjectPublicKeyInfo (P-256). The key is made at its first use.
   inline std::optional<std::vector<char>> spki(std::string_view name, std::string& why)
   {
      auto reply = vaultCall({.method = "spki", .name = std::string{name}});
      if (reply.error)
      {
         why = std::move(*reply.error);
         return {};
      }
      return std::move(reply.bytes);
   }

   /// The signature of a 32-byte digest by the service's key `name`: r and
   /// s (64 bytes, s in the lower half), which is what verify-r1 takes as
   /// a proof.
   inline std::optional<std::vector<char>> sign(std::string_view      name,
                                                std::span<const char> digest,
                                                std::string&          why)
   {
      auto reply = vaultCall({.method = "sign",
                              .name   = std::string{name},
                              .bytes  = std::vector<char>(digest.begin(), digest.end())});
      if (reply.error)
      {
         why = std::move(*reply.error);
         return {};
      }
      return std::move(reply.bytes);
   }

   /// The secret an admin set at the service's name `name` (an OAuth client
   /// secret, as typed). Nothing, with `why`, where the vault is locked or
   /// not made, or holds nothing under the name.
   inline std::optional<std::string> secret(std::string_view name, std::string& why)
   {
      auto reply = vaultCall({.method = "secret", .name = std::string{name}});
      if (reply.error)
      {
         why = std::move(*reply.error);
         return {};
      }
      if (!reply.flag)
      {
         why = "the node's vault holds no secret under this name";
         return {};
      }
      return std::string{reply.bytes.begin(), reply.bytes.end()};
   }
}  // namespace LocalService::NodeVault
