#include "XKeysCaller.hpp"

#include <psibase/dispatch.hpp>
#include <services/local/VaultSign.hpp>
#include <services/local/XKeys.hpp>

using namespace psibase;
using namespace TestService;
using namespace LocalService;

namespace
{
   constexpr std::string_view keyName = "account";

   HttpReply unavailable(const std::string& why)
   {
      return HttpReply{.status      = HttpStatus::serviceUnavailable,
                       .contentType = "text/plain",
                       .body        = {why.begin(), why.end()}};
   }
}  // namespace

// A node-local service whose key is in the node's vault, as x-signup's is:
//   POST /key    the public key (DER)
//   POST /sign   the body's actions (JSON) in a transaction signed by it
//   POST /ask    the body's action (JSON) asked as its sender, through x-keys
//   POST /ask-named   the same for a packed AskNamed: the claim names the 8
//                bytes the body gives, whatever they are (for the tests of
//                what x-keys does with such a claim)
// Each is 503 with the vault's own reason where the vault gives nothing.
std::optional<psibase::HttpReply> XKeysCaller::serveSys(psibase::HttpRequest request)
{
   auto        path = request.path();
   std::string why;
   if (path == "/key")
   {
      auto key = NodeVault::spki(keyName, why);
      if (!key)
         return unavailable(why);
      return HttpReply{.contentType = "application/octet-stream", .body = std::move(*key)};
   }
   else if (path == "/sign")
   {
      auto actions = psio::from_ijson<std::vector<Action>>(request.body);
      auto trx     = VaultSign::transaction(keyName, std::move(actions), 3, why);
      if (!trx)
         return unavailable(why);
      return HttpReply{.contentType = "application/octet-stream", .body = psio::to_pssz(*trx)};
   }
   else if (path == "/ask")
   {
      auto action = psio::from_ijson<Action>(request.body);
      auto claim  = VaultSign::claim(keyName, why);
      if (!claim)
         return unavailable(why);
      auto digest = XKeys::askDigest(action);
      auto proof  = NodeVault::sign(
          keyName, std::span<const char>{reinterpret_cast<const char*>(digest.data()), digest.size()},
          why);
      if (!proof)
         return unavailable(why);
      return HttpReply{.contentType = "application/octet-stream",
                       .body = to<XKeys>().askAs(std::move(action), std::move(*claim),
                                                 std::move(*proof))};
   }
   else if (path == "/ask-named")
   {
      auto asked = psio::from_pssz<AskNamed>(std::span<const char>{request.body});
      auto key   = NodeVault::spki(keyName, why);
      if (!key)
         return unavailable(why);
      // The 8 bytes as a claim holds them: a number, the first the lowest
      std::uint64_t named = 0;
      for (std::size_t i = 0; i < asked.checker.size(); ++i)
         named |= std::uint64_t{asked.checker[i]} << (8 * i);
      auto digest = XKeys::askDigest(asked.action);
      auto proof  = NodeVault::sign(
          keyName, std::span<const char>{reinterpret_cast<const char*>(digest.data()), digest.size()},
          why);
      if (!proof)
         return unavailable(why);
      return HttpReply{.contentType = "application/octet-stream",
                       .body = to<XKeys>().askAs(std::move(asked.action),
                                                 Claim{AccountNumber{named}, std::move(*key)},
                                                 std::move(*proof))};
   }
   return {};
}

PSIBASE_DISPATCH(XKeysCaller)
