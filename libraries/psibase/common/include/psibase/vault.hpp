#pragma once

// The node's vault as a node-local service asks it: the host function
// `vault` (doc/consensus/host-api.md, section 17). Which method there is
// and which member of the request carries what for it is
// rust/node/psinode/VAULT.md, sections 6 and 7.
//
// The two types are the vault module's (rust/psibase_vault: `Request`,
// `Reply`), packed with the members in this order. The four texts of a
// request are UTF-8: bytes in which one is not are no request.

#include <optional>
#include <psio/reflect.hpp>
#include <string>
#include <string_view>
#include <vector>

namespace psibase
{
   struct VaultRequest
   {
      std::string       method;
      std::string       name;
      std::string       passphrase;
      std::string       text;
      std::vector<char> bytes;
      /// A key's file, as the host keeps it
      std::vector<char> file;
      /// Randomness from the host, where the method needs some
      std::vector<char> entropy;
      PSIO_REFLECT(VaultRequest,
                   attr(method, utf8),
                   attr(name, utf8),
                   attr(passphrase, utf8),
                   attr(text, utf8),
                   bytes,
                   file,
                   entropy)
   };

   struct VaultReply
   {
      /// Why not, if it was not done
      std::optional<std::string> error;
      std::string                text;
      std::vector<char>          bytes;
      /// A key's file for the host to store
      std::vector<char> file;
      bool              flag = false;
      PSIO_REFLECT(VaultReply, attr(error, utf8), attr(text, utf8), bytes, file, flag)
   };

   /// What a service is told on a node that has no vault
   inline constexpr std::string_view vaultNoVault = "the node has no vault yet";
   /// What it is told for bytes that are no VaultRequest
   inline constexpr std::string_view vaultNotARequest = "not a request to the vault";
}  // namespace psibase
