#pragma once

// Not a part of `trade`: a service of the tests only. It makes one index
// request to `trade`'s index service, shaped as `trade` shapes its own, with
// the gas it is told. Installed under the account `trade` it measures what a
// request needs; installed under any other account its requests are what
// the index service must not keep.

#include <psibase/AccountNumber.hpp>
#include <psibase/Service.hpp>
#include <psio/reflect.hpp>

#include <cstdint>

namespace UserService
{
   namespace TradeNs
   {
      struct TradeProbe : psibase::Service
      {
         static constexpr auto service = psibase::AccountNumber("trade");
         /// The activity of `account` in `market`, with a trade or without
         void request(std::uint64_t gas, std::uint64_t account, std::uint32_t market, bool trade);
         /// The same with a trade of this base and this quote
         void priced(std::uint64_t gas,
                     std::uint64_t account,
                     std::uint32_t market,
                     std::uint64_t base,
                     std::uint64_t quote);
         /// Nothing at all, with arguments of the same size: what an
         /// action costs before it does anything
         void idle(std::uint64_t gas, std::uint64_t account, std::uint32_t market, bool trade);
      };
      PSIO_REFLECT(TradeProbe,
                   method(request, gas, account, market, trade),
                   method(priced, gas, account, market, base, quote),
                   method(idle, gas, account, market, trade))
      PSIBASE_REFLECT_TABLES(TradeProbe)
   }  // namespace TradeNs
}  // namespace UserService
