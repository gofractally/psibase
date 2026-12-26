#pragma once

#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>
#include <psibase/block.hpp>
#include <psibase/claims.hpp>

namespace TestService
{
   /// The body of POST /ask-named, packed: the action to ask as its sender,
   /// and the 8 bytes the claim is to name in place of the id of the code
   /// the key's checker holds.
   struct AskNamed
   {
      psibase::Action action;
      psibase::CodeId checker = {};
      PSIO_REFLECT(AskNamed, action, checker)
   };

   struct XKeysCaller : psibase::Service
   {
      static constexpr auto             service = psibase::AccountNumber{"x-keyscall"};
      std::optional<psibase::HttpReply> serveSys(psibase::HttpRequest request);
   };
   PSIO_REFLECT(XKeysCaller, method(serveSys, request))
}  // namespace TestService
