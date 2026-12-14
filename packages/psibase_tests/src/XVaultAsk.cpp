#include <optional>
#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/api.hpp>
#include <psibase/dispatch.hpp>
#include <string>

/// A node-local service that asks the node's vault, for tests of the host
/// function `vault` (doc/consensus/host-api.md, section 17).
///
/// POST /ask: the body is handed to the node as it is, as the request. The
/// reply's body is the call's result as it is, and its header
/// `X-Vault-Returned` is what the call returned (the size of the result).
/// Nothing is unpacked here: what is a request and what the reply holds is
/// the node's to say.
struct XVaultAsk : psibase::Service
{
   static constexpr auto             service = psibase::AccountNumber{"x-vaultask"};
   std::optional<psibase::HttpReply> serveSys(psibase::HttpRequest request);
};
PSIO_REFLECT(XVaultAsk, method(serveSys, request))
PSIBASE_REFLECT_TABLES(XVaultAsk)

std::optional<psibase::HttpReply> XVaultAsk::serveSys(psibase::HttpRequest request)
{
   if (request.method == "POST" && request.path() == "/ask")
   {
      const auto returned =
          psibase::raw::vault(request.body.data(), static_cast<std::uint32_t>(request.body.size()));
      // The whole result, however long the call said it is
      return psibase::HttpReply{
          .contentType = "application/octet-stream",
          .body        = psibase::getResult(),
          .headers     = {{"X-Vault-Returned", std::to_string(returned)}},
      };
   }
   return {};
}

PSIBASE_DISPATCH(XVaultAsk)
