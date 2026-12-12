#include <psibase/dispatch.hpp>
#include <psibase/psibase.hpp>
#include <services/user/Trade.hpp>

using namespace psibase;
using namespace UserService::TradeNs;

void Trade::deposit(std::uint32_t, std::uint64_t)
{
   abortMessage("not built");
}
void Trade::withdraw(std::uint32_t, std::uint64_t)
{
   abortMessage("not built");
}
std::uint32_t Trade::create(std::uint32_t, std::uint32_t, std::uint64_t, std::uint64_t)
{
   abortMessage("not built");
}
void Trade::join(std::uint32_t, std::uint64_t)
{
   abortMessage("not built");
}
void Trade::leave(std::uint32_t, std::uint64_t)
{
   abortMessage("not built");
}
std::uint64_t Trade::place(std::uint32_t, std::uint8_t, std::uint16_t, std::int8_t, std::uint64_t)
{
   abortMessage("not built");
}
void Trade::cancel(std::uint64_t)
{
   abortMessage("not built");
}
void Trade::claim(std::uint64_t)
{
   abortMessage("not built");
}
TakeResult Trade::take(std::uint32_t, std::uint8_t, std::uint64_t, std::optional<Price>, bool)
{
   abortMessage("not built");
}

PSIBASE_DISPATCH(UserService::TradeNs::Trade)
