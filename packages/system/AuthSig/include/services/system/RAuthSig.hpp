#pragma once
#include <psibase/Rpc.hpp>
#include <psibase/Service.hpp>

namespace SystemService
{
   namespace AuthSig
   {
      class RAuthSig : public psibase::Service
      {
        public:
         static constexpr auto service = psibase::AccountNumber("auth-sig+1");

         auto serveSys(psibase::HttpRequest                  request,
                       std::optional<std::int32_t>           socket,
                       std::optional<psibase::AccountNumber> user)
             -> std::optional<psibase::HttpReply>;
      };
      PSIO_REFLECT(RAuthSig,  //
                   method(serveSys, request, socket, user))
      PSIBASE_REFLECT_TABLES(RAuthSig)
   }  // namespace AuthSig
}  // namespace SystemService
