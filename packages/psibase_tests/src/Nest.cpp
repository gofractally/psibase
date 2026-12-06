#include <services/test/Nest.hpp>

#include <psibase/dispatch.hpp>

using namespace psibase;
using namespace TestService;

std::uint32_t Nest::nest(std::uint32_t n, bool print, bool abortAtBottom, std::uint32_t width)
{
   if (print)
      writeConsole("nest " + std::to_string(n) + "\n");
   if (n != 0)
   {
      if (width == 0)
         return recurse().nest(n - 1, print, abortAtBottom, width);
      return recurse().to<Nest>(peer((n - 1) % width)).nest(n - 1, print, abortAtBottom, width);
   }
   if (abortAtBottom)
      abortMessage("bottom");
   auto runs = Tables{getReceiver()}.open<NestRunsTable>();
   auto row  = runs.get({}).value_or(NestRunsRow{});
   auto before = row.count;
   ++row.count;
   runs.put(row);
   return before;
}

void Nest::setDepth(std::uint32_t n)
{
   Tables{getReceiver()}.open<NestDepthTable>().put(NestDepthRow{n});
}

std::uint32_t Nest::nestStored(bool print, bool abortAtBottom, std::uint32_t width)
{
   auto row = Tables{getReceiver()}.open<NestDepthTable>().get({}).value_or(NestDepthRow{0});
   return recurse().nest(row.n, print, abortAtBottom, width);
}

void Nest::requireRuns(std::uint32_t expected)
{
   auto row = Tables{getReceiver()}.open<NestRunsTable>().get({}).value_or(NestRunsRow{});
   check(row.count == expected, "runs=" + std::to_string(row.count));
}

PSIBASE_DISPATCH(Nest)
