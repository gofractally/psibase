#include "Probe.hpp"

#include <psibase/api.hpp>
#include <psibase/dispatch.hpp>
#include <services/user/Trade.hpp>
#include <services/user/TradeWire.hpp>

using namespace UserService::TradeNs;

void TradeProbe::request(std::uint64_t gas, std::uint64_t account, std::uint32_t market, bool trade)
{
   char  value[Index::requestWithTrade];
   char* end = Wire::activity(value, ActivityRec{account, market, ActivityKind::take, 0, 0, 1, 2, 3, 0});
   if (trade)
      end = Wire::traded(end, TradedRec{market, takeBuy, 1, 2, 3, 1, 1});
   psibase::raw::indexEvent(gas, Index::thread, Trade::indexService.value, nullptr, 0, value,
                            static_cast<std::uint32_t>(end - value), 0);
}

void TradeProbe::priced(std::uint64_t gas,
                        std::uint64_t account,
                        std::uint32_t market,
                        std::uint64_t base,
                        std::uint64_t quote)
{
   char  value[Index::requestWithTrade];
   char* end = Wire::activity(
       value, ActivityRec{account, market, ActivityKind::take, 0, 0, base, quote, 3, 0});
   end       = Wire::traded(end, TradedRec{market, takeBuy, base, quote, 3, 1, 1});
   psibase::raw::indexEvent(gas, Index::thread, Trade::indexService.value, nullptr, 0, value,
                            static_cast<std::uint32_t>(end - value), 0);
}

void TradeProbe::idle(std::uint64_t, std::uint64_t, std::uint32_t, bool) {}

PSIBASE_DISPATCH(UserService::TradeNs::TradeProbe)
